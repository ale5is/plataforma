use super::*;
use std::collections::BTreeSet;
use std::path::Path;

const RETIRED_TRANSLATIONS: &[&str] = &[
    "Always on",
    "Could not save your choice: {error}",
    "Data collection",
    "Help make Horizon faster and steadier?",
    "Horizon can send a few things to its developers. Each switch is off until you turn it on, and Settings can change it any time.",
    "No install ID: nothing has been collected",
    "Install ID {prefix}…{suffix}",
    "{count} waiting to be sent",
    "Sending is turned off here (HORIZON_TELEMETRY_URL=off)",
    "Your data",
    "Each switch is off unless you turn it on. What it sends is below it; the privacy page on playhorizon.dev says how long it is kept.",
    "Performance statistics",
    "After each session: frame-time percentiles and a 14-bucket histogram, tick times, peak memory and startup times, with your machine (OS, CPU and its cores and clocks, memory size, GPU, its memory and driver, drive type, screen size and refresh rate, laptop or desktop, on battery or not) and the settings that change performance.",
    "Crash reports",
    "When the game crashes: the error, where in Horizon's code it happened, your graphics adapter and settings. No log, no world or server, no user name in paths.",
    "Bug reports",
    "Only the reports you write and send yourself, with the game's log if you add it after reading it.",
    "Benchmark uploads",
    "The results of benchmarks you run, for the community results on playhorizon.dev.",
    "Never sent: your account name or UUID, world names, server addresses, chat, or your IP address. Each report is dated to the day, under a random install ID you can delete.",
    "\"I'm playing\" ping",
    "While you play, the game sends an anonymous \"I'm playing\" ping once a minute, so the launcher can show how many people play Horizon right now. It holds: a random number made when the game starts and forgotten when it closes, the Horizon version, your OS (Linux, macOS or Windows), and whether you have a world open to LAN or friends. It doesn't hold: your account, your install ID, world or server names, or anything you do in the game, and the server doesn't keep your IP address. It is sent whatever the switches say.",
    "HIDE",
    "PARTNER",
    "Partner",
    "Skin de Ely.by",
    "Classic arms",
    "Send nothing",
    "Couldn't load releases. {error}",
    "All notes",
    "Not prepared. Play downloads Minecraft {version} from Mojang for your account and prepares it.",
    "Unsigned: you picked these programs yourself, and Horizon can't check where they came from. Updates never replace them.",
    "Join the Discord",
    "Could not download skin from Ely.by: {error}",
    "What's new",
    "No notes yet",
    "No notes yet.",
    "No version installed yet.",
    "This Nightly's title ({title}) doesn't name its date and commit as Horizon signs them, so it can't be checked: it was not installed.",
    "Choose a version",
    "Install a release or Nightly first: an imported build plays with its game files.",
    "Start the game, or run a server for others to join.",
    "Not found. Choose the folder where your launcher keeps Minecraft.",
    "{online} of {max}",
    "Get skin from Ely.by",
    "When you report it on Discord, attach the crash report file (or paste it with Copy report) and say what you were doing.",
    "Report on Discord",
    "Ely.by skin",
    "Hide what would be sent",
    "Delete my data",
    "Builds from GitHub. Each one installs into its own folder.",
    "Add a native mod from GitHub",
    "Delete everything?",
    "View what would be sent",
    "No releases yet.",
    "Horizon's Nightly builds, newest first. Your worlds live in the game folder, so removing a version never touches them.",
    "None needed: Horizon downloads Minecraft from Mojang for your account.",
    "The game ended without a crash report. When you report it on Discord, attach latest.log from the logs folder and say what you were doing.",
    "Not prepared. Horizon can download Minecraft {version} from Mojang for your account, or use your own install.",
    "Save choices",
    "Got it",
    "Patch log",
    "Imported builds",
    "Minecraft {version} (Java Edition). Play downloads it from Mojang for your account the first time, with the Java it needs.",
    "24/7 online",
    "Your Minecraft server, {online}.",
    "15% off",
    "Get my server",
    "Ready in under a minute",
    "Support the work below",
    "Horizon is built in the open. Sponsors fund the next release.",
    "Sponsor on GitHub",
    "Patch notes",
    "What changed in each release, newest first.",
    "Loading patch notes…",
    "Couldn't load patch notes. {error}",
    "No notes for this release.",
    "Sponsor",
    "Offline launcher {version}",
    "{count} playing now",
    "{count} on the official SMP",
];

/// Active strings translated in the main locales; the remaining locale tables intentionally
/// use the English source text until those translations are contributed. Remove keys here as
/// each locale is completed, so new missing translations remain visible to this test.
const ENGLISH_FALLBACK_TRANSLATIONS: &[&str] = &[
    "All published PavoHorizon releases are installed.",
    "Checking releases…",
    "Couldn't load PavoHorizon releases. {error}",
    "Loading PavoHorizon client…",
    "No PavoHorizon client package is available.",
    "No client package available",
    "PavoHorizon releases",
    "Add a native mod",
    "Checking local bundle…",
    "Checking release…",
    "Could not import skin from Ely.by: {error}",
    "Ely.by",
    "Ely.by skin lookup requires a valid Minecraft player name (1–16 letters, numbers or underscores).",
    "Getting skin from Ely.by…",
    "Import native mod",
    "Includes manually imported builds and game versions installed from external release catalogs. Select a version to use it, or remove it here.",
    "Install and prepare a release first: PavoHorizon needs its game files.",
    "Install and update the published PavoHorizon 1.0 client. Imported builds remain separate.",
    "Checking and setting up PavoHorizon…",
    "Install and update official PavoHorizon packages. Imported builds remain separate.",
    "Install or import a compatible game build first: an imported client needs its game files.",
    "Installing the official PavoHorizon client…",
    "Manually imported builds and external game versions appear here. Select one to use it, or remove it here.",
    "Preparing Minecraft resources…",
    "Installing local mod…",
    "Local bundle: {id} {version}.",
    "Minecraft {version} (Java Edition). The launcher downloads it from Mojang the first time, then prepares it with the required Java runtime.",
    "Native mods run with full access to this computer. Only install a file you trust.",
    "No install selected. You can download Minecraft directly from Mojang or choose an existing game folder.",
    "No signed game base is published in PavoHorizon releases yet.",
    "Not installed",
    "Not prepared. Horizon can download Minecraft {version} directly from Mojang and prepare it, without Microsoft sign-in.",
    "Retry game files",
    "{name}'s skin was downloaded from Ely.by.",
    "A Nightly with this version is already installed but is not recorded as a verified official import. Remove it before importing again.",
    "Could not check the official Horizon Nightly: {error}",
    "Could not download the official Nightly SDK: {error}",
    "Could not install the official Horizon Nightly: {error}",
    "Could not load official Horizon release keys: {error}",
    "Could not save the official Nightly verification record: {error}",
    "Could not verify the official Nightly's {asset} checksum: {error}",
    "GitHub did not provide a valid SHA-256 digest for {asset}.",
    "GitHub's SDK digest does not match the official Nightly's signed checksums.",
    "GitHub's archive digest does not match the official Nightly's signed checksums.",
    "Import official Nightly",
    "Importing Nightly",
    "Loading packs…",
    "No shaders. Find them on the Mods page under Modrinth.",
    "Official Horizon Nightly import is currently supported by the Windows x64 launcher only.",
    "Official Horizon Nightly metadata: {error}",
    "Shader packs for Java instances aren't supported yet.",
    "Shaders",
    "Textures",
    "The Nightly was installed, but its verification record could not be saved: {error}. Remove it manually before retrying.",
    "The installed Nightly already has a different verification record.",
    "The official Horizon Nightly channel is not a published pre-release.",
    "The official Horizon Nightly has no asset list.",
    "The official Horizon Nightly has no full release commit.",
    "The official Horizon Nightly has no release title.",
    "The official Horizon Nightly must contain exactly one {asset}.",
    "The official Nightly SDK does not match the signed {version} build named by the release.",
    "The official Nightly has an invalid {asset} size.",
    "The official Nightly has an unexpected {asset} URL.",
    "The official Nightly is missing its signed sdk.json.",
    "The official Nightly sdk.json failed its signed SHA-256 check.",
    "The official Nightly sdk.json is invalid: {error}",
    "The official Nightly title has an invalid date.",
    "The official Nightly's release commit does not match its signed title.",
    "This Nightly's title does not name its signed date and commit.",
];

/// Every Rust file of the launcher's sources.
fn sources(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(std::fs::read_to_string(path).unwrap());
        }
    }
}

/// Read Rust tokens rather than quote positions: whitespace, comments, escaped and raw strings
/// must not hide a call or turn a quoted example into one. Recurse into macro bodies too.
fn strings_in(
    tokens: proc_macro2::TokenStream,
    asked: &mut BTreeSet<String>,
    all: &mut BTreeSet<String>,
) {
    use proc_macro2::{Delimiter, TokenTree};
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Ident(name) if name == "tr" || name == "trf" => {
                if let Some(TokenTree::Group(args)) = tokens.peek() {
                    if args.delimiter() == Delimiter::Parenthesis {
                        if let Some(TokenTree::Literal(value)) = args.stream().into_iter().next() {
                            if let Ok(value) = syn::parse_str::<syn::LitStr>(&value.to_string()) {
                                asked.insert(value.value());
                            }
                        }
                    }
                }
            }
            TokenTree::Group(group) => strings_in(group.stream(), asked, all),
            TokenTree::Literal(value) => {
                if let Ok(value) = syn::parse_str::<syn::LitStr>(&value.to_string()) {
                    all.insert(value.value());
                }
            }
            _ => {}
        }
    }
}

/// The English strings requested directly, plus every literal (some reach `tr` via a widget or
/// constant). The tables' shared key set below covers those indirect translations.
fn strings() -> (BTreeSet<String>, BTreeSet<String>) {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let (mut asked, mut all) = (BTreeSet::new(), BTreeSet::new());
    for file in &files {
        strings_in(
            file.parse().expect("valid Rust tokens"),
            &mut asked,
            &mut all,
        );
    }
    (asked, all)
}

#[test]
fn the_scan_finds_multiline_calls_without_reading_comments_or_quoted_code() {
    let code = r###"
        tr
        (
            "multiline"
        );
        trf(/* before the string */ "hello {name}", &[("name", "player")]);
        some_macro!(crate::i18n::tr(r#"raw "quotes""#));
        tr("escaped \"quotes\" and \u{4e2d}\nnext");
        tr("continued \
            line");
        // tr("line comment");
        /* tr("block comment"); */
        let example = r#"tr("quoted code")"#;
        other_tr("not a translation");
        trf_other("not a translation either");
        let indirect = "widget label";
        tr(indirect);
    "###;
    let (mut asked, mut all) = (BTreeSet::new(), BTreeSet::new());
    strings_in(code.parse().unwrap(), &mut asked, &mut all);
    assert_eq!(
        asked,
        [
            "multiline",
            "hello {name}",
            "raw \"quotes\"",
            "escaped \"quotes\" and 中\nnext",
            "continued line",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    );
    assert!(all.contains("widget label"));
    assert!(asked.is_subset(&all));
    assert!(!all.contains("line comment"));
    assert!(!all.contains("block comment"));
}

fn holes(s: &str) -> BTreeSet<&str> {
    s.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .collect()
}

#[test]
fn every_language_has_every_string_the_code_asks_for() {
    let (mut asked, all) = strings();
    assert!(asked.contains("Language"), "the scan finds tr(\"…\")");
    let tables: Vec<_> = Language::ALL
        .into_iter()
        .filter(|language| *language != Language::English)
        .map(|language| {
            let table: HashMap<String, String> = serde_json::from_str(language.source())
                .unwrap_or_else(|e| panic!("lang/{}.json: {e}", language.code()));
            (language, table)
        })
        .collect();
    // A label passed through a widget or a constant is not a literal argument to `tr`. Once
    // translated in any language it must exist in all of them, not silently fall back to English.
    // Retired launcher features may still have old entries in downloaded language tables; they
    // are inert and must not reintroduce those removed UI surfaces.
    for (_, table) in &tables {
        asked.extend(
            table
                .keys()
                .filter(|key| {
                    !RETIRED_TRANSLATIONS.contains(&key.as_str())
                        && !ENGLISH_FALLBACK_TRANSLATIONS.contains(&key.as_str())
                })
                .cloned(),
        );
    }
    for (language, table) in &tables {
        let missing: Vec<_> = asked
            .iter()
            .filter(|s| {
                !table.contains_key(*s) && !ENGLISH_FALLBACK_TRANSLATIONS.contains(&s.as_str())
            })
            .collect();
        assert!(
            missing.is_empty(),
            "lang/{}.json lacks {missing:#?}",
            language.code()
        );
        let unused: Vec<_> = table
            .keys()
            .filter(|s| {
                !all.contains(*s)
                    && !RETIRED_TRANSLATIONS.contains(&s.as_str())
                    && !ENGLISH_FALLBACK_TRANSLATIONS.contains(&s.as_str())
            })
            .collect();
        assert!(
            unused.is_empty(),
            "lang/{}.json has strings the code no longer has: {unused:#?}",
            language.code()
        );
        for (en, said) in table {
            assert_eq!(holes(en), holes(said), "{}: {en:?}", language.code());
            assert!(
                !said.trim().is_empty(),
                "{}: {en:?} is empty",
                language.code()
            );
        }
    }
}

#[test]
fn the_system_language_is_the_first_one_the_launcher_has() {
    assert_eq!(Language::pick(["pl-PL", "en-US"]), Language::Polish);
    assert_eq!(Language::pick(["ja-JP", "en-US"]), Language::Japanese);
    assert_eq!(Language::parse("ja_JP.UTF-8"), Some(Language::Japanese));
    assert_eq!(Language::pick(["tr-TR", "en-US"]), Language::Turkish);
    assert_eq!(Language::parse("tr_TR.UTF-8"), Some(Language::Turkish));
    assert_eq!(Language::parse("pl_PL.UTF-8"), Some(Language::Polish));
    assert_eq!(Language::pick(["fr-CH", "en-US"]), Language::French);
    assert_eq!(Language::pick(["it-IT", "ja"]), Language::Italian);
    assert_eq!(Language::pick(["tlh", "ru_RU.UTF-8"]), Language::Russian);
    assert_eq!(Language::pick(["tlh", "zh-Hans-CN"]), Language::Chinese);
    assert_eq!(Language::pick(["tlh", "ja"]), Language::Japanese);
    assert_eq!(Language::pick(["de-CH", "ru_RU.UTF-8"]), Language::German);
    assert_eq!(Language::pick(["de-DE", "ja"]), Language::German);
    assert_eq!(Language::pick(["de-DE", "zh-Hans-CN"]), Language::German);
    assert_eq!(Language::pick(["es-ES", "en-US"]), Language::Spanish);
    assert_eq!(
        Language::pick(["pt-BR", "en-US"]),
        Language::PortugueseBrazil
    );
    assert_eq!(Language::pick(["ko", "it-IT"]), Language::Korean);
    assert_eq!(Language::pick(["uk-UA", "ru-RU"]), Language::Ukrainian);
    assert_eq!(Language::parse("uk_UA.UTF-8"), Some(Language::Ukrainian));
    assert_eq!(
        Language::parse("pt_BR.UTF-8"),
        Some(Language::PortugueseBrazil)
    );
    assert_eq!(Language::parse("pt-BR"), Some(Language::PortugueseBrazil));
    assert_eq!(Language::parse("pt-PT"), Some(Language::Portuguese)); // European Portuguese now has its own table
    assert_eq!(Language::parse("it_IT.UTF-8"), Some(Language::Italian));
    assert_eq!(Language::pick(["nb-NO", "en-US"]), Language::Norwegian);
    assert_eq!(Language::parse("nn_NO.UTF-8"), Some(Language::Norwegian));
    assert_eq!(Language::pick([]), Language::English);
    assert_eq!(Language::parse("FR"), Some(Language::French));
    assert_eq!(Language::parse("french"), None);
    assert_eq!(Language::parse("DE"), Some(Language::German));
    assert_eq!(Language::parse("ES"), Some(Language::Spanish));
    assert_eq!(Language::parse("german"), None);
    assert_eq!(Language::parse("ZH"), Some(Language::Chinese));
    assert_eq!(serde_json::to_string(&Language::German).unwrap(), "\"de\"");
    assert_eq!(serde_json::to_string(&Language::Chinese).unwrap(), "\"zh\"");
    assert_eq!(serde_json::to_string(&Language::Russian).unwrap(), "\"ru\"");
    assert_eq!(serde_json::to_string(&Language::Spanish).unwrap(), "\"es\"");
    assert_eq!(
        serde_json::to_string(&Language::PortugueseBrazil).unwrap(),
        "\"pt-br\""
    );
}

#[test]
fn a_missing_string_shows_in_english() {
    assert_eq!(tr_in(Language::Polish, "Settings"), "Ustawienia");
    assert_eq!(tr_in(Language::Japanese, "Settings"), "設定");
    assert_eq!(tr_in(Language::Turkish, "Settings"), "Ayarlar");
    assert_eq!(tr_in(Language::French, "Settings"), "Paramètres");
    assert_eq!(tr_in(Language::Russian, "Settings"), "Настройки");
    assert_eq!(tr_in(Language::German, "Settings"), "Einstellungen");
    assert_eq!(tr_in(Language::Chinese, "Settings"), "设置");
    assert_eq!(tr_in(Language::Spanish, "Settings"), "Ajustes");
    assert_eq!(tr_in(Language::Ukrainian, "Settings"), "Налаштування");
    assert_eq!(tr_in(Language::English, "Settings"), "Settings");
    assert_eq!(tr_in(Language::French, "No such string"), "No such string");
    assert_eq!(
        tr_in(Language::PortugueseBrazil, "Settings"),
        "Configurações"
    );
}

#[test]
fn polish_entries_are_valid_and_keep_placeholders() {
    let (_, all) = strings();
    let table: HashMap<String, String> = serde_json::from_str(Language::Polish.source()).unwrap();
    for (en, said) in &table {
        assert!(
            all.contains(en) || RETIRED_TRANSLATIONS.contains(&en.as_str()),
            "unused Polish string: {en:?}"
        );
        assert!(!said.trim().is_empty(), "empty Polish string: {en:?}");
        assert_eq!(holes(en), holes(said), "Polish: {en:?}");
    }
}
