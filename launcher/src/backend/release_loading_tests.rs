use super::*;

#[test]
fn upstream_repository_releases_are_neither_game_nor_launcher_updates() {
    let game = Release {
        tag: "v0.2.97".into(),
        name: "Horizon".into(),
        date: String::new(),
        time: String::new(),
        asset: Some((
            "https://github.com/horizon-rust/horizon/releases/download/v0.2.97/game.zip".into(),
            1,
        )),
        asset_sha256: None,
        prerelease: false,
        nightly: None,
    };
    let launcher = Release {
        tag: "launcher@99.0.0".into(),
        name: "Horizon Launcher".into(),
        date: String::new(),
        time: String::new(),
        asset: Some((
            "https://github.com/horizon-rust/horizon/releases/download/launcher@99.0.0/launcher.zip".into(),
            1,
        )),
        asset_sha256: None,
        prerelease: false,
        nightly: None,
    };
    assert!(is_upstream_release_url(
        game.asset.as_ref().unwrap().0.as_str()
    ));
    assert!(is_upstream_release_url(
        launcher.asset.as_ref().unwrap().0.as_str()
    ));
    assert!(!is_upstream_release_url(
        "https://github.com/gerdaroot/Horizon-Offline-Launcher/releases/download/nightly/horizon-windows-x64.zip"
    ));
    assert!(launcher_update_from(&[launcher], "launcher@1.4.4").is_none());
}

#[test]
fn upstream_launcher_game_release_assets_are_never_installable() {
    assert!(is_upstream_release_url(
        "https://github.com/horizon-rust/horizon/releases/download/v0.2.97/game.zip"
    ));
    assert!(!is_upstream_release_url(
        "https://github.com/ale5is/plataforma/releases/download/client@1.0.13/PavoHorizon-client-windows-x64.zip"
    ));
    assert!(!is_upstream_release_url(
        "https://github.com/gerdaroot/Horizon-Offline-Launcher/releases/download/v0.2.97/game.zip"
    ));
    assert!(!is_upstream_release_url("https://example.test/game.zip"));
}
