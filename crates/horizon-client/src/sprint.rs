//! LocalPlayer sprint decisions around KeyboardInput.tick. Conditions are the
//! current player queries; setting sprint dispatches to the live attribute state.
use crate::input;

#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub shift: bool,
    pub sprint: bool,
    /// A controller stick's move vector (`[left, forward]`, Horizon's own),
    /// used instead of the keys' direction while it is pushed.
    pub analog: Option<[f32; 2]>,
    /// The hysteretic direction keys of a stock controller stick this tick.
    /// `None` for keyboard input or axes overridden by a native movement hook.
    pub stick: Option<[bool; 4]>,
}
impl Keys {
    pub fn direction(self) -> [f32; 2] {
        match self.analog {
            Some(v) => v,
            None => input::keyboard_direction(self.forward, self.backward, self.left, self.right),
        }
    }
    /// Add a stick's movement and direction keys. Stock sticks pass their
    /// hysteretic sectors; other movement providers retain per-axis behavior.
    pub fn with_stick(mut self, stick: Option<[f32; 2]>, held: Option<[bool; 4]>) -> Self {
        // `None` means this tick has no controller sample. Clear only the
        // controller metadata; keyboard flags already present on `self` stay.
        self.stick = None;
        self.analog = None;
        if let Some(v) = stick {
            let [forward, backward, left, right] = held.unwrap_or_else(|| axis_keys(v));
            self.stick = held;
            self.forward |= forward;
            self.backward |= backward;
            self.left |= left;
            self.right |= right;
            self.analog = Some(v);
        }
        self
    }
}

/// Per-axis key flags for a movement vector supplied by a native hook.
pub fn axis_keys([left, forward]: [f32; 2]) -> [bool; 4] {
    const AXIS_KEY: f32 = 0.3;
    [
        forward > AXIS_KEY,
        forward < -AXIS_KEY,
        left > AXIS_KEY,
        left < -AXIS_KEY,
    ]
}
#[derive(Clone, Copy, Debug, Default)]
pub struct SprintState {
    pub trigger_time: i32,
    pub previous_forward: bool,
    pub previous_shift: bool,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Conditions {
    pub sprinting: bool,
    pub mobility_restricted: bool,
    pub passenger: bool,
    pub vehicle_can_sprint: bool,
    pub vehicle_local: bool,
    pub enough_food: bool,
    pub may_fly: bool,
    pub flying: bool,
    pub shallow_water: bool,
    pub slow_item: bool,
    pub fall_flying: bool,
    pub under_water: bool,
    pub moving_slowly: bool,
    pub swimming: bool,
    pub in_water: bool,
    pub on_ground: bool,
    pub horizontal_collision: bool,
    pub minor_horizontal_collision: bool,
}
impl Conditions {
    fn possible(self, allow_shallow_water: bool) -> bool {
        !self.mobility_restricted
            && if self.passenger {
                self.vehicle_can_sprint && self.vehicle_local
            } else {
                self.enough_food || self.may_fly
            }
            && (allow_shallow_water || !self.shallow_water)
    }
    fn can_start(self, forward: bool) -> bool {
        !self.sprinting
            && forward
            && self.possible(self.flying)
            && !self.slow_item
            && (!self.fall_flying || self.under_water)
            && (!self.moving_slowly || self.under_water)
    }
    fn should_stop(self, forward: bool, shift: bool) -> bool {
        if self.swimming {
            !self.possible(true) || !self.in_water || (!forward && !self.on_ground && !shift)
        } else {
            !self.possible(self.flying)
                || !forward
                || (self.horizontal_collision && !self.minor_horizontal_collision)
        }
    }
}
impl SprintState {
    /// Runs the sprint phase. The default vanilla sprint window is seven ticks;
    /// it is supplied so the options binding can also select 0..10. The setter
    /// is called for every native request, including repeated true requests.
    pub fn tick<E>(
        &mut self,
        keys: Keys,
        conditions: Conditions,
        window: i32,
        mut set_sprinting: impl FnMut(bool) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.trigger_time > 0 {
            self.trigger_time -= 1;
        }
        let old_forward = self.previous_forward;
        let old_shift = self.previous_shift;
        // A stock stick sprints only in its held forward sectors, not merely
        // because a hard strafe has a tiny positive forward component. Keyboard
        // forward remains additive when a stock stick is also being used. A
        // native axis override retains vanilla impulse semantics.
        let forward = match (keys.analog, keys.stick) {
            (Some(_), Some([ahead, ..])) => ahead || keys.forward,
            _ => keys.direction()[1] > 1.0e-5,
        };
        self.previous_forward = forward;
        self.previous_shift = keys.shift;
        if old_shift || (conditions.slow_item && !conditions.passenger) || keys.backward {
            self.trigger_time = 0;
        }
        let mut sprinting = conditions.sprinting;
        if conditions.can_start(forward) {
            if !old_forward {
                if self.trigger_time > 0 {
                    set_sprinting(true)?;
                    sprinting = true;
                } else {
                    self.trigger_time = window;
                }
            }
            if keys.sprint {
                set_sprinting(true)?;
                sprinting = true;
            }
        }
        if sprinting && conditions.should_stop(forward, keys.shift) {
            set_sprinting(false)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn standing() -> Conditions {
        Conditions {
            enough_food: true,
            on_ground: true,
            ..Conditions::default()
        }
    }

    fn step(state: &mut SprintState, keys: Keys, sprinting: &mut bool) {
        let current = *sprinting;
        let mut next = current;
        state
            .tick(
                keys,
                Conditions {
                    sprinting: current,
                    ..standing()
                },
                7,
                |value| {
                    next = value;
                    Ok::<(), ()>(())
                },
            )
            .unwrap();
        *sprinting = next;
    }

    /// A stock stick at `v` that held `previous` last tick.
    fn stick(v: [f32; 2], previous: [bool; 4]) -> Keys {
        let held = crate::gamepad::eight_direction_keys_held(v, previous);
        Keys::default().with_stick(Some(v), Some(held))
    }

    #[test]
    fn a_stock_stick_strafing_left_does_not_sprint() {
        let mut state = SprintState::default();
        let mut sprinting = false;
        let mut keys = stick([0.98, 0.17], [false; 4]);
        keys.sprint = true;
        assert!(!keys.forward);
        step(&mut state, keys, &mut sprinting);
        assert!(!sprinting);
    }

    #[test]
    fn keyboard_forward_still_sprints_while_stock_stick_strafes_left() {
        let mut state = SprintState::default();
        let mut sprinting = false;
        let mut left = stick([0.98, 0.17], [false; 4]);
        left.sprint = true;
        step(&mut state, left, &mut sprinting);
        assert!(!sprinting, "left stick alone is not forward");

        let mut keyboard_forward = left;
        keyboard_forward.forward = true;
        step(&mut state, keyboard_forward, &mut sprinting);
        assert!(
            sprinting,
            "keyboard forward remains active alongside stock strafe"
        );
    }

    #[test]
    fn only_a_real_double_tap_of_stock_stick_forward_sprints() {
        let at = |degrees: f32, tilt: f32| {
            let (s, c) = degrees.to_radians().sin_cos();
            [tilt * s, tilt * c]
        };
        let run = |samples: &[[f32; 2]]| {
            let (mut state, mut sprinting, mut held) = (SprintState::default(), false, [false; 4]);
            for &v in samples {
                let keys = stick(v, held);
                held = keys.stick.unwrap_or_default();
                step(&mut state, keys, &mut sprinting);
            }
            sprinting
        };
        let resting: Vec<_> = (0..12).map(|i| at(0.0, [0.31, 0.29][i % 2])).collect();
        assert!(!run(&resting));
        assert!(!run(&[at(20.0, 0.31), at(27.0, 0.29), at(27.0, 0.31)]));
        assert!(!run(&[at(60.0, 0.6), at(71.0, 0.6), at(67.0, 0.6)]));
        assert!(run(&[at(0.0, 1.0), [0.0, 0.0], at(0.0, 1.0)]));
    }

    #[test]
    fn server_sprint_combines_keyboard_and_stock_stick_flags() {
        let keyboard = Keys {
            forward: true,
            ..Keys::default()
        };
        let with = |v: [f32; 2], sprint: bool| {
            let held = crate::gamepad::eight_direction_keys(v);
            let mut keys = keyboard.with_stick(Some(v), Some(held));
            keys.analog = None;
            keys.sprint = sprint;
            keys
        };
        let (left, back) = ([1.0, 0.0], [0.0, -1.0]);
        let (mut state, mut sprinting) = (SprintState::default(), false);
        step(&mut state, with(left, true), &mut sprinting);
        assert!(sprinting, "W + Sprint can start while the stick is left");
        step(&mut state, keyboard, &mut sprinting);
        step(&mut state, with(left, false), &mut sprinting);
        assert!(sprinting, "left does not cancel keyboard forward");
        step(&mut state, with(back, false), &mut sprinting);
        assert!(!sprinting, "forward and back cancel");
        step(&mut state, with(back, true), &mut sprinting);
        assert!(!sprinting);
    }

    #[test]
    fn native_axis_override_drops_stock_sector_classification() {
        let mut keys = stick([0.98, 0.17], [false; 4]);
        assert!(keys.stick.is_some());
        // This is the invalidation performed by remote.rs when the native
        // movement hook changes either axis.
        keys.stick = None;
        keys.analog = Some([0.0, 0.2]);
        keys.forward = true;
        keys.sprint = true;
        let mut state = SprintState::default();
        let mut sprinting = false;
        step(&mut state, keys, &mut sprinting);
        assert!(
            sprinting,
            "mod-provided forward keeps vanilla axis semantics"
        );
    }

    #[test]
    fn non_stock_movement_keeps_per_axis_key_thresholds() {
        let flags = |v| {
            let keys = Keys::default().with_stick(Some(v), None);
            assert!(keys.stick.is_none());
            [keys.forward, keys.backward, keys.left, keys.right]
        };
        assert_eq!(flags([0.29, 0.29]), [false; 4]);
        assert_eq!(flags([0.31, 0.90]), [true, false, true, false]);
        assert_eq!(flags([-0.5, 0.0]), [false, false, false, true]);
    }

    #[test]
    fn no_stick_sample_clears_stale_metadata_without_clearing_keyboard() {
        let keys = Keys {
            forward: true,
            ..stick([0.0, 1.0], [true, false, false, false])
        }
        .with_stick(None, None);
        assert!(keys.forward);
        assert_eq!(keys.analog, None);
        assert_eq!(keys.stick, None);
    }

    /// Vanilla sprint is a state. Releasing the sprint key, including on the
    /// jump tick, keeps it while forward is held; releasing forward stops it.
    #[test]
    fn sprint_survives_releasing_the_key_through_a_jump() {
        let mut state = SprintState::default();
        let mut sprinting = false;
        step(
            &mut state,
            Keys {
                forward: true,
                sprint: true,
                ..Keys::default()
            },
            &mut sprinting,
        );
        assert!(sprinting);
        step(
            &mut state,
            Keys {
                forward: true,
                jump: true,
                ..Keys::default()
            },
            &mut sprinting,
        );
        assert!(
            sprinting,
            "a jump after the sprint key comes up must stay a sprint"
        );
        step(
            &mut state,
            Keys {
                jump: true,
                ..Keys::default()
            },
            &mut sprinting,
        );
        assert!(!sprinting);
    }
}
