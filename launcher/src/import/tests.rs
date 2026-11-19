use super::*;
use crate::export::{export, Format};
use std::io::Write;
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "horizon-launcher-import-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn zip_file(path: &Path, files: &[(&str, &[u8])]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Makes instances as folders of `root`, refusing a name already taken, as the launcher does.
fn maker(root: &Path) -> impl Fn(&str) -> Result<Instance, String> + '_ {
    move |name: &str| {
        let home = root.join(crate::modpacks::slug(name));
        if home.exists() {
            return Err(instances::name_taken(name));
        }
        fs::create_dir_all(&home).unwrap();
        Ok(Instance {
            id: crate::modpacks::slug(name),
            name: name.into(),
            kind: instances::Kind::Own,
            work: home.clone(),
            home,
            icon: None,
            group: None,
            version: None,
            played: Duration::ZERO,
            last_played: None,
            launch: Default::default(),
            java: None,
        })
    }
}

const NONE: &dyn Fn(&str, f32) = &|_, _| {};

/// Bytes `build_import::is_game` accepts as a game build: this platform's
/// executable magic followed by the mod API mark every Horizon program
/// carries. Not a real program -- `what` only has to recognise one.
fn fake_program() -> Vec<u8> {
    let magic: &[u8] = if cfg!(windows) {
        b"MZ"
    } else if cfg!(target_os = "macos") {
        &[0xcf, 0xfa, 0xed, 0xfe]
    } else {
        b"ELF"
    };
    let mut bytes = magic.to_vec();
    bytes.extend_from_slice(&horizon_mods::api_level::MARK);
    bytes
}

#[test]
fn says_what_a_dropped_file_is() {
    let dir = scratch("what");
    let mrpack = |name: &str, deps: &str| {
        let path = dir.join(name);
        let index = format!(r#"{{"formatVersion":1,"name":"P","files":[],"dependencies":{deps}}}"#);
        zip_file(&path, &[("modrinth.index.json", index.as_bytes())]);
        path
    };
    let cases: Vec<(PathBuf, Result<Dropped, ()>)> = vec![
        (
            mrpack("shared.mrpack", r#"{"minecraft":"26.3"}"#),
            Ok(Dropped::Instance),
        ),
        (
            mrpack(
                "java.mrpack",
                r#"{"minecraft":"1.21.1","fabric-loader":"0.16"}"#,
            ),
            Ok(Dropped::Modpack),
        ),
        {
            let p = dir.join("cf.zip");
            zip_file(
                &p,
                &[("manifest.json", b"{}"), ("overrides/config/a.toml", b"")],
            );
            (p, Ok(Dropped::Modpack))
        },
        {
            let p = dir.join("rp.zip");
            zip_file(&p, &[("pack.mcmeta", b"{}"), ("assets/a.png", b"")]);
            (p, Ok(Dropped::Pack(packs::Kind::Resource)))
        },
        {
            let p = dir.join("dp.zip");
            zip_file(
                &p,
                &[
                    ("pack.mcmeta", b"{}"),
                    ("data/a/function/f.mcfunction", b""),
                ],
            );
            (p, Ok(Dropped::DataPack))
        },
        {
            let p = dir.join("sp.zip");
            zip_file(&p, &[("shaders/final.fsh", b"")]);
            (p, Ok(Dropped::Pack(packs::Kind::Shader)))
        },
        {
            let p = dir.join("glow.hshader");
            put(&p, b"PK");
            (p, Ok(Dropped::Pack(packs::Kind::Shader)))
        },
        {
            let p = dir.join("locally-downloaded.jar");
            put(&p, b"not inspected until install");
            (p, Ok(Dropped::ModFile))
        },
        {
            let p = dir.join("locally-downloaded.hnmod");
            put(&p, b"not inspected until install");
            (p, Ok(Dropped::ModFile))
        },
        {
            let p = dir.join("locally-downloaded.hmod");
            put(&p, b"not inspected until install");
            (p, Ok(Dropped::ModFile))
        },
        {
            let p = dir.join("folder.zip");
            zip_file(
                &p,
                &[("options.txt", b"lang:fr_ch\n"), ("saves/W/level.dat", b"")],
            );
            (p, Ok(Dropped::Instance))
        },
        // A game build: the Windows program, taken on its extension without
        // being read, so `build_import` is the one to say why a file is not a
        // game for this computer.
        {
            let p = dir.join("horizon-client.exe");
            put(&p, b"not read");
            (p, Ok(Dropped::Build))
        },
        // A browser's second copy keeps the extension, so it is a build too.
        {
            let p = dir.join("horizon-client (1).exe");
            put(&p, b"not read");
            (p, Ok(Dropped::Build))
        },
        // A build for Linux or macOS has no extension: read, and recognised
        // by its magic and the mod API mark.
        {
            let p = dir.join("horizon-client");
            put(&p, &fake_program());
            (p, Ok(Dropped::Build))
        },
        // An Actions artifact is a zip around the program: nothing a pack or
        // an instance holds matches, so the build check is the one that does.
        {
            let p = dir.join("artifact.zip");
            // Named as the game is on this platform: from_zip looks for that
            // entry, which is horizon-client.exe on Windows.
            zip_file(&p, &[(crate::backend::CLIENT, fake_program().as_slice())]);
            (p, Ok(Dropped::Build))
        },
        // Named as the game but holding nothing like it: not a build.
        {
            let p = dir.join("horizon-client-notes");
            put(&p, b"just notes");
            (p, Err(()))
        },
        // An extensionless file that is not the game is still nothing.
        {
            let p = dir.join("README");
            put(&p, b"hello");
            (p, Err(()))
        },
        {
            let p = dir.join("random.zip");
            zip_file(&p, &[("readme.txt", b"")]);
            (p, Err(()))
        },
        {
            let p = dir.join("picture.png");
            put(&p, b"png");
            (p, Err(()))
        },
    ];
    for (file, want) in cases {
        assert_eq!(what(&file).map_err(|_| ()), want, "{}", file.display());
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn local_mod_files_require_the_matching_instance_kind() {
    let dir = scratch("local-mod-kind");
    let jar = dir.join("example.jar");
    let hmod = dir.join("example.hmod");
    let hnmod = dir.join("example.hnmod");
    put(&jar, b"not a jar");
    put(&hmod, b"not a content bundle");
    put(&hnmod, b"not a native bundle");
    let jar_error = install_local_mod(&dir, &jar, false, false).unwrap_err();
    let vanilla_error = install_local_mod(&dir, &jar, true, false).unwrap_err();
    let content_error = install_local_mod(&dir, &hmod, true, false).unwrap_err();
    let native_error = install_local_mod(&dir, &hnmod, true, false).unwrap_err();
    assert!(jar_error.contains("Java instance"), "{jar_error}");
    assert!(vanilla_error.contains("Java instance"), "{vanilla_error}");
    assert!(content_error.contains("Horizon content mod"), "{content_error}");
    assert!(native_error.contains("Horizon native mod"), "{native_error}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn installs_a_local_jar_in_a_loader_instance_and_rejects_duplicate_ids() {
    let dir = scratch("local-jar-install");
    let home = dir.join("game");
    let jar = dir.join("local-test.jar");
    zip_file(
        &jar,
        &[(
            "fabric.mod.json",
            br#"{"schemaVersion":1,"id":"local_test","version":"1.0.0","name":"Local Test"}"#,
        )],
    );
    install_local_mod(&home, &jar, true, true).unwrap();
    assert!(home.join("mods/local-test.jar").is_file());
    let entry = installed::Installed::load(&home).entries.remove(0);
    assert_eq!(entry.project, "local_test");
    assert_eq!(entry.checksum, "LOCAL");
    let duplicate = install_local_mod(&home, &jar, true, true).unwrap_err();
    assert!(duplicate.contains("already installed"), "{duplicate}");
    crate::browser::java_instance::remove(&home, "local_test").unwrap();
    assert!(!home.join("mods/local-test.jar").exists());
    assert!(installed::Installed::load(&home).entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn removes_a_disabled_local_java_jar_without_leaving_an_orphan() {
    let dir = scratch("local-jar-disabled-remove");
    let home = dir.join("game");
    let jar = dir.join("local-test.jar");
    zip_file(
        &jar,
        &[(
            "fabric.mod.json",
            br#"{ "schemaVersion": 1, "id": "local_test", "version": "1.0.0", "name": "Local Test" }"#,
        )],
    );
    install_local_mod(&home, &jar, true, true).unwrap();
    let entry = installed::Installed::load(&home).entries.remove(0);
    crate::browser::java_instance::set_on(&home, &entry, false).unwrap();
    assert!(!home.join("mods/local-test.jar").exists());
    assert!(home.join("mods/local-test.jar.disabled").is_file());

    installed::remove(&home, "local_test").unwrap();

    assert!(!home.join("mods/local-test.jar").exists());
    assert!(!home.join("mods/local-test.jar.disabled").exists());
    assert!(installed::Installed::load(&home).entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn installs_a_local_data_only_hmod() {
    let dir = scratch("local-hmod-install");
    let home = dir.join("game");
    let hmod = dir.join("local-test.hmod");
    let manifest = br#"id = "local_test"
name = "Local Test"
version = "1.0.0"
api = "0.2"
side = "both"
capabilities = ["registries"]
"#;
    zip_file(
        &hmod,
        &[
            ("horizon-mod.toml", manifest),
            ("assets/local_test/test.txt", b"content"),
        ],
    );
    install_local_mod(&home, &hmod, false, false).unwrap();
    assert!(home.join("horizon-mods/local_test.hmod").is_file());
    assert!(crate::browser::java::is_enabled(&home, "local_test"));
    assert_eq!(
        installed::Installed::load(&home).entries[0].project,
        "local_test"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn native_code_detection_covers_hybrid_hmod_bundles() {
    let dir = scratch("local-native-detection");
    let content = dir.join("content.hmod");
    let hybrid = dir.join("hybrid.hmod");
    let native = dir.join("native.hnmod");
    zip_file(&content, &[("horizon-mod.toml", b"id = \"content\"\n")]);
    zip_file(&hybrid, &[("horizon-native.json", br#"{"schema":1}"#)]);
    put(&native, b"native bundle");

    assert!(!local_mod_has_native_code(&content).unwrap());
    assert!(local_mod_has_native_code(&hybrid).unwrap());
    assert!(local_mod_has_native_code(&native).unwrap());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn installs_a_local_native_hmod_with_its_content_together() {
    let dir = scratch("local-hybrid-hmod-install");
    let home = dir.join("game");
    let hmod = dir.join("local-hybrid.hmod");
    let horizon_revision = "a".repeat(40);
    let mixins_revision = "b".repeat(40);
    let native_manifest = format!(
        r#"{{"schema":1,"id":"local_hybrid","version":"1.0.0","game":"26.3","horizon":"{horizon_revision}","mixins":"{mixins_revision}"}}"#
    );
    let mixin = format!(
        "[mod]\nid = \"local_hybrid\"\nversion = \"1.0.0\"\n[compatibility]\nhorizon_revision = \"{horizon_revision}\"\n"
    );
    let content_manifest = br#"id = "local_hybrid"
name = "Local Hybrid"
version = "1.0.0"
api = "0.2"
side = "both"
capabilities = ["registries"]
"#;
    zip_file(
        &hmod,
        &[
            ("horizon-native.json", native_manifest.as_bytes()),
            ("mixins/local_hybrid/horizon-mixin.toml", mixin.as_bytes()),
            ("mixins/local_hybrid/hook.rs", b"fn hook() {}"),
            ("horizon-mod.toml", content_manifest),
        ],
    );

    install_local_mod(&home, &hmod, false, false).unwrap();

    assert!(home.join("horizon-native-mods/local_hybrid.hnmod").is_file());
    assert!(home.join("horizon-mods/local_hybrid.hmod").is_file());
    assert!(crate::browser::java::is_enabled(&home, "local_hybrid"));
    assert_eq!(
        installed::Installed::load(&home).entries[0].project,
        "local_hybrid"
    );
    let duplicate = install_local_mod(&home, &hmod, false, false).unwrap_err();
    assert!(duplicate.contains("already installed"), "{duplicate}");

    let removed = installed::remove(&home, "local_hybrid").unwrap();
    assert!(removed.file.ends_with("local_hybrid.hnmod"));
    assert!(!home.join("horizon-native-mods/local_hybrid.hnmod").exists());
    assert!(!home.join("horizon-mods/local_hybrid.hmod").exists());
    assert!(installed::Installed::load(&home).entries.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_export_comes_back_as_an_instance_and_nothing_escapes_its_folder() {
    let dir = scratch("roundtrip");
    let home = dir.join("from");
    put(&home.join("options.txt"), b"lang:fr_ch\n");
    put(&home.join("resourcepacks/Glass.zip"), b"glass");
    put(
        &home.join("horizon-mods/coords/horizon-mod.toml"),
        b"id = \"coords\"\n",
    );
    put(&home.join("saves/Base/region/r.0.0.mca"), b"region");
    put(&home.join("saves/Base/level.dat"), b"not nbt");
    let made = dir.join("instances");
    for format in [Format::Mrpack, Format::Zip] {
        let out = dir.join(format!("Shared.{}", format.extension()));
        export(&home, "Shared", format, &["Base".into()], &[], &out).unwrap();
        let i = import_into(&out, NONE, &maker(&made)).unwrap();
        for f in [
            "options.txt",
            "resourcepacks/Glass.zip",
            "horizon-mods/coords/horizon-mod.toml",
            "saves/Base/region/r.0.0.mca",
        ] {
            assert_eq!(
                fs::read(i.home.join(f)).unwrap(),
                fs::read(home.join(f)).unwrap(),
                "{f}"
            );
        }
    }
    // The .mrpack took the pack's name; the zip came second and got "(2)".
    assert!(made.join("shared").is_dir() && made.join("shared-2").is_dir());

    // A zip that reaches out of its folder, or carries what an instance doesn't keep.
    let evil = dir.join("evil.zip");
    zip_file(
        &evil,
        &[
            ("options.txt", b"ok"),
            ("../outside.txt", b"no"),
            ("saves/../../up.txt", b"no"),
            ("logs/latest.log", b"no"),
            ("session.json", b"no"),
        ],
    );
    let i = import_into(&evil, NONE, &maker(&made)).unwrap();
    assert!(i.home.join("options.txt").is_file());
    assert!(!dir.join("outside.txt").exists() && !made.join("up.txt").exists());
    assert!(!i.home.join("logs").exists() && !i.home.join("session.json").exists());

    // A file to download from anywhere but Modrinth is refused, and the half-made folder goes.
    let index = r#"{"formatVersion":1,"name":"Far","dependencies":{"minecraft":"26.3"},
        "files":[{"path":"resourcepacks/x.zip","hashes":{"sha1":"00","sha512":"00"},
        "downloads":["https://example.com/x.zip"],"fileSize":1}]}"#;
    let far = dir.join("far.mrpack");
    zip_file(&far, &[("modrinth.index.json", index.as_bytes())]);
    let refused = import_into(&far, NONE, &maker(&made)).unwrap_err();
    assert!(refused.contains("resourcepacks/x.zip"), "{refused}");
    assert!(!made.join("far").exists());

    let java = dir.join("java.mrpack");
    zip_file(
        &java,
        &[(
            "modrinth.index.json",
            br#"{"name":"J","files":[],"dependencies":{"neoforge":"21"}}"#,
        )],
    );
    assert!(import_into(&java, NONE, &maker(&made)).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_java_pack_cannot_plant_the_browsers_list() {
    let dir = scratch("planted-list");
    let made = dir.join("instances");
    let pack = dir.join("planted.mrpack");
    let list = br#"{"entries":[{"source":"modrinth","project":"p","slug":"p","title":"p",
        "kind":"mod","version":"1","number":"1","file":"mods/a.jar",
        "checksum":"SHA-512:00","page":""}]}"#;
    zip_file(
        &pack,
        &[
            (
                "modrinth.index.json",
                br#"{"name":"Planted","files":[],"dependencies":{"fabric-loader":"0.16"}}"#,
            ),
            ("overrides/mod-browser.json", list),
            ("client-overrides/Mod-Browser.json", list),
            ("overrides/mods/a.jar", b"jar"),
        ],
    );
    let i = import_mrpack_into(&pack, NONE, &maker(&made)).unwrap();
    assert!(i.home.join("mods/a.jar").is_file());
    let names: Vec<_> = fs::read_dir(&i.home)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["mods"]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_zip_bomb_stops_at_the_limit_and_leaves_nothing() {
    let dir = scratch("bomb");
    let made = dir.join("instances");
    // 64 KiB of zeros compresses to almost nothing; the limit here is 16 KiB.
    let bomb = dir.join("bomb.zip");
    zip_file(
        &bomb,
        &[
            ("options.txt", b"ok"),
            ("saves/Big/region/r.0.0.mca", &[0u8; 64 << 10]),
        ],
    );
    assert!(fs::metadata(&bomb).unwrap().len() < 4 << 10);
    let refused = import_any(&bomb, NONE, &maker(&made), false, 16 << 10).unwrap_err();
    assert!(refused.contains("more than 16 KiB"), "{refused}");
    assert!(!made.join("bomb").exists(), "the half-made instance goes");
    // Under the limit, all of it comes in; the limit counts every file together.
    let two = dir.join("two.zip");
    zip_file(
        &two,
        &[
            ("options.txt", &[1u8; 8 << 10]),
            ("servers.dat", &[2u8; 8 << 10]),
        ],
    );
    let i = import_any(&two, NONE, &maker(&made), false, 16 << 10).unwrap();
    assert_eq!(fs::read(i.home.join("servers.dat")).unwrap().len(), 8 << 10);
    let three = dir.join("three.zip");
    zip_file(
        &three,
        &[
            ("options.txt", &[1u8; 8 << 10]),
            ("servers.dat", &[2u8; 8 << 10 | 1]),
        ],
    );
    assert!(import_any(&three, NONE, &maker(&made), false, 16 << 10).is_err());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_mrpack_bomb_stops_at_the_limit_too() {
    // import_mrpack_into takes every path a pack carries (a Java instance): the same cap applies.
    let dir = scratch("mrpack-bomb");
    let made = dir.join("instances");
    let pack = dir.join("bomb.mrpack");
    zip_file(
        &pack,
        &[
            (
                "modrinth.index.json",
                br#"{"name":"Bomb","files":[],"dependencies":{"fabric-loader":"0.16"}}"#,
            ),
            ("overrides/kubejs/data.bin", &[0u8; 64 << 10]),
        ],
    );
    let refused = import_any(&pack, NONE, &maker(&made), true, 16 << 10).unwrap_err();
    assert!(refused.contains("more than 16 KiB"), "{refused}");
    assert!(!made.join("bomb").exists(), "the half-made instance goes");
    fs::remove_dir_all(&dir).unwrap();
}
