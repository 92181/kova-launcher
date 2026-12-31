use launcher_core::{InstallState, Storefront};
use launcher_stores::{
    parse_app_manifest, parse_gogdl_progress_line, parse_legendary_library_json,
    parse_legendary_progress_line, parse_library_folders, parse_login_users,
};
use std::path::PathBuf;

#[test]
fn parses_steam_library_folders_vdf() {
    let fixture = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"123456"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"label"		"SSD"
	}
}
"#;
    let folders = parse_library_folders(fixture).unwrap();
    assert_eq!(folders.len(), 2);
    assert_eq!(folders[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
    assert_eq!(folders[1], PathBuf::from(r"D:\SteamLibrary"));
}

#[test]
fn parses_steam_loginusers_vdf() {
    let fixture = r#"
"users"
{
	"76561198012345678"
	{
		"AccountName"		"alice"
		"PersonaName"		"AliceDeck"
		"MostRecent"		"1"
	}
	"76561198087654321"
	{
		"AccountName"		"bob"
		"PersonaName"		"BobPC"
		"MostRecent"		"0"
	}
}
"#;
    let users = parse_login_users(fixture).unwrap();
    assert_eq!(users.len(), 2);
    assert!(users[0].most_recent);
    assert_eq!(users[0].steam_id_64, "76561198012345678");
    assert_eq!(users[0].persona_name, "AliceDeck");
}

#[test]
fn parses_steam_appmanifest_installed_and_downloading() {
    let installed_acf = r#"
"AppState"
{
	"appid"		"620"
	"name"		"Portal 2"
	"StateFlags"		"4"
	"installdir"		"Portal 2"
	"SizeOnDisk"		"12884901888"
	"BytesToDownload"		"0"
	"BytesDownloaded"		"0"
}
"#;
    let m1 = parse_app_manifest(installed_acf).unwrap();
    assert_eq!(m1.app_id, "620");
    assert!(m1.is_fully_installed());
    assert!(!m1.is_downloading());

    let downloading_acf = r#"
"AppState"
{
	"appid"		"1091500"
	"name"		"Cyberpunk 2077"
	"StateFlags"		"1026"
	"installdir"		"Cyberpunk 2077"
	"SizeOnDisk"		"0"
	"BytesToDownload"		"60000000000"
	"BytesDownloaded"		"15000000000"
}
"#;
    let m2 = parse_app_manifest(downloading_acf).unwrap();
    assert!(m2.is_downloading());
    assert!(!m2.is_fully_installed());
    assert_eq!(m2.bytes_downloaded, 15_000_000_000);
}

#[test]
fn parses_gogdl_progress_formats() {
    let json_line = r#"{"downloaded": 52428800, "total": 104857600, "speed": 10485760, "progress": 50.0}"#;
    let u1 = parse_gogdl_progress_line(json_line).unwrap();
    assert_eq!(u1.downloaded_bytes, 52_428_800);
    assert_eq!(u1.total_bytes, 104_857_600);
    assert_eq!(u1.speed_bps, 10_485_760);

    let text_line = "Progress: 42.5% Downloaded: 425.0 MiB / 1000.0 MiB Speed: 25.0 MiB/s";
    let u2 = parse_gogdl_progress_line(text_line).unwrap();
    assert!((u2.percent.unwrap() - 42.5).abs() < 0.01);
    assert!(u2.total_bytes > u2.downloaded_bytes);
    assert!(u2.speed_bps > 20_000_000);

    let gogdl_progress = "[PROGRESS] INFO: = Progress: 45.23 123456789/987654321, Running for: 00:01:23, ETA: 00:02:33";
    let u3 = parse_gogdl_progress_line(gogdl_progress).unwrap();
    assert!((u3.percent.unwrap() - 45.23).abs() < 0.01);
    assert_eq!(u3.downloaded_bytes, 123_456_789);
    assert_eq!(u3.total_bytes, 987_654_321);
    assert_eq!(u3.eta_seconds, Some(153));

    let gogdl_speed =
        "[PROGRESS] INFO:  + Download\t- 1.50 MiB/s (raw) / 2.20 MiB/s (decompressed)";
    let u4 = parse_gogdl_progress_line(gogdl_speed).unwrap();
    assert_eq!(u4.speed_bps, (1.5 * 1024.0 * 1024.0) as u64);
}

#[test]
fn parses_legendary_library_and_progress() {
    let list_json = r#"[
        {
            "app_name": "Sugar",
            "app_title": "Rocket League",
            "metadata": {
                "developer": "Psyonix",
                "categories": [
                    { "path": "public" },
                    { "path": "games" },
                    { "path": "applications" }
                ],
                "keyImages": [
                    { "type": "DieselGameBoxTall", "url": "https://cdn.example/rl_tall.jpg" },
                    { "type": "DieselGameBox", "url": "https://cdn.example/rl_hero.jpg" }
                ]
            }
        },
        {
            "app_name": "Dialogue3d61f2afb1a6V24",
            "app_title": "Dialogue Plugin",
            "metadata": {
                "categories": [
                    { "path": "plugins/engine" },
                    { "path": "plugins" },
                    { "path": "asset-format/game-engine/unreal-engine" }
                ]
            }
        },
        {
            "app_name": "CloseCom5c91086f58a0V17",
            "app_title": "Close Combat: Swordsman",
            "metadata": {
                "categories": [
                    { "path": "projects" },
                    { "path": "asset-format/game-engine/unreal-engine" },
                    { "path": "projects/completeprojects" }
                ]
            }
        }
    ]"#;
    let status_json = r#"{
        "games_installed": [
            {
                "app_name": "Sugar",
                "install_path": "C:\\Games\\RocketLeague",
                "executable": "Binaries\\Win64\\RocketLeague.exe",
                "install_size": 24000000000
            }
        ]
    }"#;

    let games = parse_legendary_library_json(list_json, status_json).unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].storefront, Storefront::Epic);
    assert_eq!(
        games[0].cover_url.as_deref(),
        Some("https://cdn.example/rl_tall.jpg")
    );
    assert!(matches!(games[0].install_state, InstallState::Installed { .. }));

    let line1 = "[DLManager] INFO: = Progress: 45.2% (1234/2730 MiB), Running for 00:01:23, ETA: 00:01:40";
    let p1 = parse_legendary_progress_line(line1).unwrap();
    assert!((p1.percent.unwrap() - 45.2).abs() < 0.01);
    assert!(p1.total_bytes > p1.downloaded_bytes);

    let line2 = "[DLManager] INFO: + Download - 18.50 MiB/s (raw) / 18.50 MiB/s (decompressed)";
    let p2 = parse_legendary_progress_line(line2).unwrap();
    assert!(p2.speed_bps > 18_000_000);
}
