use launcher_core::{
    AccountInfo, AppConfig, AuthState, CURRENT_SCHEMA_VERSION, DatabaseStore, DownloadStatus,
    DownloadTask, GameId, GameLaunchConfig, GameRecord, InstallState, LauncherPaths, LibraryFilter,
    LibraryIndex, LibraryQuery, LibrarySort, LibraryStore, PlatformSupport, Storefront,
};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "deck_launcher_test_{}_{}",
        name,
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn redb_crud_and_schema_version() {
    let dir = temp_dir("redb_crud");
    let db_path = dir.join("library.redb");
    let store = DatabaseStore::open(&db_path).unwrap();

    assert_eq!(store.schema_version().unwrap(), Some(CURRENT_SCHEMA_VERSION));

    let mut g1 = GameRecord::new(Storefront::Steam, "620", "Portal 2");
    g1.install_state = InstallState::Installed {
        install_path: PathBuf::from("/games/Portal 2"),
        executable: None,
        size_bytes: 12_000_000_000,
    };
    g1.is_favorite = true;
    g1.playtime_seconds = 3600;
    store.upsert_game(&g1).unwrap();

    let fetched = store.get_game(&g1.id).unwrap().unwrap();
    assert_eq!(fetched.title, "Portal 2");
    assert_eq!(fetched.sort_title, "portal 2");
    assert!(fetched.is_favorite);
    assert!(fetched.install_state.is_installed());

    let mut cfg = GameLaunchConfig::default();
    cfg.runner_id = Some("proton-ge-9-20".into());
    cfg.gamemode_enabled = true;
    store.upsert_game_config(&g1.id, &cfg).unwrap();
    let fetched_cfg = store.get_game_config(&g1.id).unwrap().unwrap();
    assert_eq!(fetched_cfg.runner_id.as_deref(), Some("proton-ge-9-20"));
    assert!(fetched_cfg.gamemode_enabled);

    let dl = DownloadTask {
        task_id: "gog:1234".into(),
        game_id: GameId::new(Storefront::Gog, "1234"),
        title: "Hollow Knight".into(),
        storefront: Storefront::Gog,
        status: DownloadStatus::Active,
        downloaded_bytes: 512,
        total_bytes: 1024,
        speed_bps: 100,
        eta_seconds: Some(5),
        is_read_only: false,
        install_dir: Some(PathBuf::from("/games/Hollow Knight")),
        updated_at: 1700000000,
    };
    store.upsert_download_task(&dl).unwrap();
    assert_eq!(store.list_download_tasks().unwrap().len(), 1);

    let acc = AccountInfo {
        storefront: Storefront::Gog,
        username: Some("player1".into()),
        account_id: Some("42".into()),
        auth_state: AuthState::Authenticated,
        last_sync_at: Some(1700000100),
    };
    store.upsert_account(&acc).unwrap();
    assert_eq!(
        store.get_account(Storefront::Gog).unwrap().unwrap().username.as_deref(),
        Some("player1")
    );

    assert!(store.remove_game(&g1.id).unwrap());
    assert!(store.get_game(&g1.id).unwrap().is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn serde_forward_compatible_deserialization() {
    // Minimal legacy GameRecord JSON omitting newer optional fields
    let legacy_json = r#"{
        "id": { "storefront": "gog", "app_id": "1207658924" },
        "title": "The Witcher 3",
        "storefront": "gog",
        "store_app_id": "1207658924"
    }"#;
    let mut rec: GameRecord = serde_json::from_str(legacy_json).unwrap();
    rec.ensure_sort_title();
    assert_eq!(rec.title, "The Witcher 3");
    assert_eq!(rec.sort_title, "witcher 3");
    assert_eq!(rec.install_state, InstallState::NotInstalled);
    assert_eq!(rec.platform_support, PlatformSupport::Windows);
    assert_eq!(rec.playtime_seconds, 0);
    assert!(!rec.is_favorite);
    assert!(!rec.is_hidden);

    let legacy_cfg = r#"{}"#;
    let cfg: GameLaunchConfig = serde_json::from_str(legacy_cfg).unwrap();
    assert!(cfg.runner_id.is_none());
    assert!(!cfg.gamemode_enabled);
    assert!(cfg.env_vars.is_empty());
}

#[test]
fn library_index_filter_search_and_sort() {
    let mut g1 = GameRecord::new(Storefront::Steam, "10", "The Outer Worlds");
    g1.install_state = InstallState::Installed {
        install_path: PathBuf::from("/games/ow"),
        executable: None,
        size_bytes: 100,
    };
    g1.playtime_seconds = 1200;
    g1.last_played_at = Some(100);
    g1.is_favorite = true;

    let mut g2 = GameRecord::new(Storefront::Gog, "20", "A Short Hike");
    g2.playtime_seconds = 5400;
    g2.last_played_at = Some(300);

    let mut g3 = GameRecord::new(Storefront::Epic, "30", "Alan Wake 2");
    g3.install_state = InstallState::Installed {
        install_path: PathBuf::from("/games/aw2"),
        executable: Some(PathBuf::from("AlanWake2.exe")),
        size_bytes: 200,
    };
    g3.playtime_seconds = 300;
    g3.last_played_at = Some(200);

    let mut g4 = GameRecord::new(Storefront::Steam, "40", "Hidden Demo");
    g4.is_hidden = true;

    let index = LibraryIndex::load(vec![g1, g2, g3, g4], vec![], vec![], vec![]);

    // All excludes hidden
    let all = index.query(&LibraryQuery {
        filter: LibraryFilter::All,
        sort: LibrarySort::TitleAsc,
        search: String::new(),
        include_hidden: false,
    });
    assert_eq!(
        all.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
        vec!["Alan Wake 2", "The Outer Worlds", "A Short Hike"]
    );

    // Installed
    let installed = index.query(&LibraryQuery {
        filter: LibraryFilter::Installed,
        sort: LibrarySort::LastPlayed,
        search: String::new(),
        include_hidden: false,
    });
    assert_eq!(
        installed.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
        vec!["Alan Wake 2", "The Outer Worlds"]
    );

    // Playtime sort + substring search
    let searched = index.query(&LibraryQuery {
        filter: LibraryFilter::All,
        sort: LibrarySort::PlaytimeDesc,
        search: "a".into(),
        include_hidden: false,
    });
    assert_eq!(
        searched.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(),
        vec!["A Short Hike", "Alan Wake 2"]
    );

    // Favorites
    let favs = index.query(&LibraryQuery {
        filter: LibraryFilter::Favorites,
        sort: LibrarySort::LastPlayed,
        search: String::new(),
        include_hidden: false,
    });
    assert_eq!(favs.len(), 1);
    assert_eq!(favs[0].store_app_id, "10");
}

#[test]
fn library_store_preserves_user_metadata_on_sync() {
    let dir = temp_dir("store_sync");
    let paths = LauncherPaths::from_roots(dir.join("cfg"), dir.join("data")).unwrap();
    let store = LibraryStore::open_with_paths(paths).unwrap();

    let mut initial = GameRecord::new(Storefront::Steam, "400", "Portal");
    initial.is_favorite = true;
    initial.playtime_seconds = 7200;
    initial.last_played_at = Some(5000);
    store.upsert_game(initial).unwrap();

    let synced = GameRecord::new(Storefront::Steam, "400", "Portal");
    store
        .merge_synced_games(Storefront::Steam, vec![synced], true)
        .unwrap();

    let after = store.get_game(&GameId::new(Storefront::Steam, "400")).unwrap();
    assert!(after.is_favorite);
    assert_eq!(after.playtime_seconds, 7200);
    assert_eq!(after.last_played_at, Some(5000));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn auto_hide_missing_artwork_runs_once_per_game() {
    let dir = temp_dir("autohide");
    let paths = LauncherPaths::from_roots(dir.join("cfg"), dir.join("data")).unwrap();
    let store = LibraryStore::open_with_paths(paths).unwrap();

    let missing = GameRecord::new(Storefront::Steam, "1", "No Cover");
    let mut covered = GameRecord::new(Storefront::Steam, "2", "Has Cover");
    let cover_path = dir.join("cover.png");
    std::fs::write(&cover_path, b"cover").unwrap();
    covered.cover_local_path = Some(cover_path);

    store.upsert_game(missing.clone()).unwrap();
    store.upsert_game(covered.clone()).unwrap();

    assert_eq!(store.apply_missing_artwork_autohide().unwrap(), 1);
    let hidden = store.get_game(&missing.id).unwrap();
    assert!(hidden.is_hidden);
    assert!(hidden.auto_hide_checked);
    let visible = store.get_game(&covered.id).unwrap();
    assert!(!visible.is_hidden);
    assert!(visible.auto_hide_checked);

    store.toggle_hidden(&missing.id).unwrap();
    assert!(!store.get_game(&missing.id).unwrap().is_hidden);

    let synced = GameRecord::new(Storefront::Steam, "1", "No Cover");
    store
        .merge_synced_games(Storefront::Steam, vec![synced], false)
        .unwrap();
    assert_eq!(store.apply_missing_artwork_autohide().unwrap(), 0);
    assert!(!store.get_game(&missing.id).unwrap().is_hidden);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_roundtrip_toml() {
    let dir = temp_dir("cfg_roundtrip");
    let path = dir.join("config.toml");
    let mut cfg = AppConfig::load_or_default(&path).unwrap();
    cfg.steam.custom_steam_path = Some("/tmp/Steam".into());
    cfg.display.fullscreen = false;
    cfg.save(&path).unwrap();

    let loaded = AppConfig::load_or_default(&path).unwrap();
    assert_eq!(
        loaded.steam.custom_steam_path.as_deref(),
        Some(std::path::Path::new("/tmp/Steam"))
    );
    assert!(!loaded.display.fullscreen);

    let _ = std::fs::remove_dir_all(&dir);
}
