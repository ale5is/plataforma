//! Login state for Minecraft 26.4.1: X25519 key exchange, connection options,
//! login plugin queries and the finished game profile. Legacy RSA login is
//! decoded by the client before this typed 26.4 packet decoder is invoked.
use crate::{
    buf::{Bool, BytesN, Codec, Ident, Long, Opt, Str, StrN, UByte, Uuid, VarInt},
    packet, packet_enum,
    packets::Empty,
};
use std::marker::PhantomData;

/// A bounded list: the vanilla profile codec allows at most 16 properties.
pub struct ListN<T, const N: usize>(PhantomData<T>);
impl<T: Codec<T>, const N: usize> Codec<Vec<T>> for ListN<T, N> {
    fn read(r: &mut crate::buf::Reader) -> crate::Result<Vec<T>> {
        let count = r.count(N)?;
        (0..count).map(|_| T::read(r)).collect()
    }
    fn write(values: &Vec<T>, w: &mut crate::buf::Writer) {
        w.varint(values.len() as i32);
        for value in values {
            T::write(value, w);
        }
    }
}
/// Bounded remainder codec for the 1 MiB login plugin payload limit.
pub struct RestN<const N: usize>;
impl<const N: usize> Codec<Vec<u8>> for RestN<N> {
    fn read(r: &mut crate::buf::Reader) -> crate::Result<Vec<u8>> {
        if r.remaining() > N {
            return Err(crate::Error::new(format!("payload exceeds {N} bytes")));
        }
        Ok(r.rest().to_vec())
    }
    fn write(value: &Vec<u8>, w: &mut crate::buf::Writer) {
        w.bytes(value);
    }
}

packet!(
    /// com.mojang.authlib.properties.Property.
    Property {
        name: String => StrN<64>,
        value: String => Str,
        signature: Option<String> => Opt<StrN<1024>>,
    }
);
packet!(
    /// ByteBufCodecs.GAME_PROFILE.
    GameProfile {
        uuid: u128 => Uuid,
        name: String => StrN<16>,
        properties: Vec<Property> => ListN<Property, 16>,
    }
);
packet!(Disconnect { reason_json: String => StrN<262144> });
packet!(
    /// ClientboundKeyPacket: server salt, identity, X25519 public key and auth flag.
    Key {
        salt: i64 => Long,
        server_id: String => StrN<20>,
        public_key: Vec<u8> => BytesN<384>,
        should_authenticate: bool => Bool,
    }
);
packet!(
    /// ClientboundLoginFinishedPacket and its negotiated connection options.
    LoginFinished {
        profile: GameProfile => GameProfile,
        session: u128 => Uuid,
        options: u8 => UByte,
    }
);
packet!(SetupCompression { threshold: i32 => VarInt });
packet!(ApplyOptions { options: u8 => UByte });
pub const MAX_QUERY_PAYLOAD: usize = 1_048_576;
packet!(CustomQuery {
    transaction: i32 => VarInt,
    channel: String => Ident,
    data: Vec<u8> => RestN<MAX_QUERY_PAYLOAD>,
});
packet!(CookieRequest { key: String => Ident });

packet_enum!(Clientbound, crate::ids::login::clientbound {
    Disconnect(Disconnect) = LOGIN_DISCONNECT,
    Key(Key) = KEY,
    LoginFinished(LoginFinished) = LOGIN_FINISHED,
    SetupCompression(SetupCompression) = SETUP_COMPRESSION,
    CustomQuery(CustomQuery) = CUSTOM_QUERY,
    CookieRequest(CookieRequest) = COOKIE_REQUEST,
    ApplyOptions(ApplyOptions) = APPLY_OPTIONS,
});

packet!(ServerHello { name: String => StrN<16>, uuid: u128 => Uuid });
packet!(
    /// ServerboundKeyPacket: client's X25519 SPKI and fixed 32-byte integrity MAC.
    ClientKey {
        client_key: Vec<u8> => BytesN<384>,
        signature: [u8; 32] => FixedSignature,
    }
);
pub struct FixedSignature;
impl Codec<[u8; 32]> for FixedSignature {
    fn read(r: &mut crate::buf::Reader) -> crate::Result<[u8; 32]> {
        let mut value = [0u8; 32];
        value.copy_from_slice(r.bytes(32)?);
        Ok(value)
    }
    fn write(value: &[u8; 32], w: &mut crate::buf::Writer) {
        w.bytes(value);
    }
}
packet!(CustomQueryAnswer {
    transaction: i32 => VarInt,
    payload: Option<Vec<u8>> => Opt<RestN<MAX_QUERY_PAYLOAD>>,
});
packet!(CookieResponse { key: String => Ident, payload: Option<Vec<u8>> => Opt<BytesN<5120>> });

packet_enum!(Serverbound, crate::ids::login::serverbound {
    Hello(ServerHello) = HELLO,
    Key(ClientKey) = KEY,
    CustomQueryAnswer(CustomQueryAnswer) = CUSTOM_QUERY_ANSWER,
    LoginAcknowledged(Empty) = LOGIN_ACKNOWLEDGED,
    CookieResponse(CookieResponse) = COOKIE_RESPONSE,
    OptionsApplied(Empty) = OPTIONS_APPLIED,
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::round_trip;

    #[test]
    fn login_round_trips() {
        let profile = GameProfile {
            uuid: crate::crypto::offline_uuid("Horizon"),
            name: "Horizon".into(),
            properties: vec![Property {
                name: "textures".into(),
                value: "e30=".into(),
                signature: None,
            }],
        };
        for packet in [
            Clientbound::Disconnect(Disconnect {
                reason_json: "{\\\"text\\\":\\\"bye\\\"}".into(),
            }),
            Clientbound::Key(Key {
                salt: -7,
                server_id: "server".into(),
                public_key: vec![1, 2, 3, 4],
                should_authenticate: true,
            }),
            Clientbound::LoginFinished(LoginFinished {
                profile,
                session: 7,
                options: crate::crypto::OPTION_COMPRESSION,
            }),
            Clientbound::SetupCompression(SetupCompression { threshold: 256 }),
            Clientbound::ApplyOptions(ApplyOptions {
                options: crate::crypto::OPTION_ENCRYPTION,
            }),
            Clientbound::CustomQuery(CustomQuery {
                transaction: 3,
                channel: "velocity:player_info".into(),
                data: vec![1],
            }),
            Clientbound::CookieRequest(CookieRequest { key: "a:b".into() }),
        ] {
            round_trip(packet, Clientbound::encode, Clientbound::decode);
        }
        for packet in [
            Serverbound::Hello(ServerHello {
                name: "Horizon".into(),
                uuid: 1,
            }),
            Serverbound::Key(ClientKey {
                client_key: vec![9; 44],
                signature: [8; 32],
            }),
            Serverbound::CustomQueryAnswer(CustomQueryAnswer {
                transaction: 3,
                payload: None,
            }),
            Serverbound::LoginAcknowledged(Empty),
            Serverbound::CookieResponse(CookieResponse {
                key: "a:b".into(),
                payload: Some(vec![1]),
            }),
            Serverbound::OptionsApplied(Empty),
        ] {
            round_trip(packet, Serverbound::encode, Serverbound::decode);
        }
    }

    #[test]
    fn profile_properties_and_query_payloads_are_bounded() {
        let mut writer = crate::buf::Writer::new();
        writer.varint(17);
        assert!(GameProfile::read(&mut crate::buf::Reader::new(&writer.data)).is_err());
        assert!(
            RestN::<MAX_QUERY_PAYLOAD>::read(&mut crate::buf::Reader::new(&vec![
                0;
                MAX_QUERY_PAYLOAD
                    + 1
            ]))
            .is_err()
        );
    }
}
