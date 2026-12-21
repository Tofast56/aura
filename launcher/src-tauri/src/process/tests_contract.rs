use super::*;
use crate::tests_contract::isolated;
use serde_json::{json, to_value};
use std::collections::BTreeMap;

fn fixture(root: &Path) -> Config {
    let game = root.join("game $ 雪");
    fs::create_dir_all(&game).unwrap();
    fs::create_dir_all(root.join("shader-replace")).unwrap();
    fs::write(game.join(GAME_EXE), "").unwrap();
    fs::write(root.join("aura.exe"), "").unwrap();
    Config {
        paths: config::Paths {
            larp_exe: root.join("aura.exe"),
            game_dir: game,
            cache_dir: root.join("warm cache"),
            data_dir: root.join("profile"),
            ..Default::default()
        },
        ..Default::default()
    }
}

// Expand only the expected paths. Keep the actual argv and env byte-for-byte,
// including Windows separators, spaces and the spelling of the supplied root.
fn expand(root: &Path, value: &str) -> String {
    match value.strip_prefix("@/") {
        Some(path) => root
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .into_os_string()
            .into_string()
            .unwrap(),
        None => value.to_owned(),
    }
}

fn environment_snapshot(child: &Command) -> BTreeMap<String, Option<String>> {
    child
        .get_envs()
        .map(|(key, value)| {
            (
                key.to_string_lossy().to_ascii_uppercase(),
                value.map(|value| value.to_string_lossy().into_owned()),
            )
        })
        .collect()
}

fn environment_for_action(
    config: &Config,
    root: &Path,
    kind: Kind,
    write: bool,
    warp: Option<&std::ffi::OsStr>,
) -> Command {
    environment::child_environment_for_adapter(
        &LaunchContext,
        config,
        root,
        kind,
        write,
        environment::LaunchAdapter {
            warp,
            display: None,
            nvidia_arch: || Some("ampere".into()),
        },
    )
    .unwrap()
}

fn assert_environment_contract(
    child: &Command,
    config: &Config,
    root: &Path,
    kind: Kind,
    write: bool,
    warp: Option<&std::ffi::OsStr>,
) {
    let expected = environment_for_action(config, root, kind, write, warp);
    assert_eq!(
        environment_snapshot(child),
        environment_snapshot(&expected),
        "{kind:?}"
    );
}

fn assert_command(child: &Command, root: &Path, args: &[&str]) {
    assert_eq!(child.get_program(), root.join("aura.exe").as_os_str());
    assert_eq!(child.get_current_dir(), Some(root));
    assert_eq!(
        child
            .get_args()
            .map(|v| v.to_str().unwrap())
            .collect::<Vec<_>>(),
        args.iter().map(|s| expand(root, s)).collect::<Vec<_>>()
    );
}

fn action(config: &Config, root: &Path, kind: Kind, translate: bool) -> Command {
    config.validate().unwrap();
    let mut child = prepare_command_for_adapter(config, root, kind, None).unwrap();
    append_action_args(&mut child, config, kind, translate);
    assert_environment_contract(&child, config, root, kind, true, None);
    child
}

#[test]
fn default_play_command() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let config = fixture(root);
    assert_eq!(runtime_dir(&config.paths.larp_exe).unwrap(), root);
    let child = action(&config, root, Kind::Play, false);
    assert_command(
        &child,
        root,
        &[
            "run",
            "@/game $ 雪/game_scarlett_master.exe",
            "--execute",
            "--console",
            "series-s",
            "--",
            "-skipToIIS",
        ],
    );
    assert!(config.paths.game_dir.join("bindings.ini").is_file());
    assert!(config.paths.cache_dir.join("shaders").is_dir());
}

#[test]
fn configured_play_and_balanced_have_distinct_environment_contracts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.launch = config::LaunchOptions {
        console: "series-x".into(),
        resolution: "2560x1440".into(),
        skip_intro: false,
        stream_budget: Some(3072),
        card_budget: Some(6144),
        kept_mips_mb: Some(512),
        ultimate_edition: true,
        vice_city_pack: true,
        dlss_preset: "K".into(),
        dlss_int8: "m-int8".into(),
        mip_bias: Some(-0.5),
        subrender_workers: 5,
        lazy_pipelines: true,
        prepare_mode: "balanced".into(),
        perf_overlay: true,
        hide_pipeline_banner: true,
        game_language: "pt-BR".into(),
        ultrawide: true,
        disable_native_mods: true,
        allow_tearing: false,
        vsync: true,
        async_compute: false,
        weather_fix: true,
        rain_fix: true,
        gpu_crash_diagnostics: true,
        ds_input: PlayStationInput::Sdl,
        ds_triggers: false,
        ds_trigger_strength: "weak".into(),
        ds_lightbar: "amber".into(),
        ds_haptics: false,
        dstorage_cache_gb: Some(0),
        ..Default::default()
    };
    config
        .theme
        .colors
        .insert("accent".into(), "#abcdef".into());
    config.paths.bindings = root.join("custom.ini");
    fs::write(&config.paths.bindings, "").unwrap();
    for (dir, marker) in [
        ("dlss", "nvngx_dlss.dll"),
        ("fsr", "amd_fidelityfx_loader_dx12.dll"),
        ("xess", "libxess_fg.dll"),
        ("dlss-int8", "dlssg_sm86.dll"),
        ("streamline", "sl.interposer.dll"),
        ("mfg", "MFGUnlocker.dll"),
    ] {
        let folder = config.paths.game_dir.join("bin").join(dir);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(marker), "").unwrap();
    }
    // Beside the runner wins over the same marker under game/bin.
    fs::create_dir(root.join("dlss")).unwrap();
    fs::write(root.join("dlss/nvngx_dlss.dll"), "").unwrap();
    settings::save(
        &config.paths.data_dir,
        &Values::from([
            ("frame_generator".into(), "dlss".into()),
            ("frame_generation".into(), "2x".into()),
        ]),
    )
    .unwrap();

    assert_command(
        &action(&config, root, Kind::Shaders, false),
        root,
        &[
            "prepare-shaders",
            "@/game $ 雪",
            "--console",
            "series-x",
            "--pipelines",
        ],
    );
    assert!(!root.join(MFG_UI_INI).exists());

    assert_command(
        &action(&config, root, Kind::Play, false),
        root,
        &[
            "run",
            "@/game $ 雪/game_scarlett_master.exe",
            "--execute",
            "--console",
            "series-x",
            "--stream-budget",
            "3072",
            "--card-budget",
            "6144",
            "--",
        ],
    );
    assert!(!root.join(MFG_UI_INI).exists());
}

#[test]
fn prepare_and_legacy_translate_argv() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    for (mode, translate, args) in [
        (
            "full",
            false,
            &[
                "prepare-shaders",
                "@/game $ 雪",
                "--console",
                "series-s",
                "--pipelines",
            ][..],
        ),
        (
            "fast",
            false,
            &["prepare-shaders", "@/game $ 雪", "--console", "series-s", "--pipelines"],
        ),
        (
            "balanced",
            false,
            &["prepare-shaders", "@/game $ 雪", "--console", "series-s", "--pipelines"],
        ),
        ("full", true, &["translate", "@/game $ 雪", "--pipelines"]),
        ("fast", true, &["translate", "@/game $ 雪", "--pipelines"]),
    ] {
        config.launch.prepare_mode = mode.into();
        assert_command(&action(&config, root, Kind::Shaders, translate), root, args);
    }
    config.launch.prepare_mode = "balanced".into();
    let mut warp =
        prepare_command_for_adapter(&config, root, Kind::Shaders, Some("1".as_ref())).unwrap();
    append_action_args(&mut warp, &config, Kind::Shaders, false);
    assert_environment_contract(&warp, &config, root, Kind::Shaders, true, Some("1".as_ref()));
    assert_command(
        &warp,
        root,
        &[
            "prepare-shaders",
            "@/game $ 雪",
            "--console",
            "series-s",
            "--pipelines",
        ],
    );
    assert!(!config.paths.data_dir.exists());
    assert!(!config.paths.game_dir.join("bindings.ini").exists());
    assert!(config.paths.cache_dir.join("shaders").is_dir());
}

#[test]
fn preparation_can_omit_a_relative_profile_but_play_requires_absolute_data() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.paths.data_dir = "relative".into();
    assert!(prepare_command(&config, root, Kind::Play).is_err());
    for mode in ["fast", "full", "balanced"] {
        config.launch.prepare_mode = mode.into();
        let child = action(&config, root, Kind::Shaders, false);
        assert!(
            !child
                .get_envs()
                .any(|(key, value)| key == "LARP_DATA_DIR" && value.is_some())
        );
    }
    config.paths.data_dir = root.join("profile");
    config.paths.cache_dir = "relative".into();
    for kind in [Kind::Play, Kind::Shaders] {
        assert!(prepare_command(&config, root, kind).is_err());
    }
}

#[test]
#[cfg(windows)]
fn only_an_unsupported_failed_preparation_can_fall_back_and_never_balanced() {
    use std::os::windows::process::ExitStatusExt;

    let runner = Runner::default();
    let decide = |kind, mode, code, line: &str| {
        let mut diagnostics = Diagnostics::default();
        diagnostics.observe(kind, &Line { source: "stderr", text: String::from(line) }, line);
        let report = RunReport {
            exit: ExitStatus::from_raw(code),
            pid: 0,
            started: 0,
            unknown_prepare: unsupported_preparation(line),
            compatibility_mode: false,
            diagnostics,
        };
        runner.should_translate(kind, &report, mode)
    };
    let console = "error: unexpected argument '--console' found";
    for mode in ["fast", "balanced", "full"] {
        let message = decide(Kind::Shaders, mode, 2, console).unwrap_err().to_string();
        assert!(message.contains("older release") && message.contains("bundled aura.exe"));
        assert!(message.contains("Settings → Launcher → Folders → AURA core"));
        assert!(decide(Kind::Shaders, mode, 2, &format!("prepare-shaders: {console}")).is_err());
    }
    assert!(!decide(Kind::Play, "fast", 2, console).unwrap());
    assert!(!decide(Kind::Shaders, "fast", 0, console).unwrap());
    assert!(!decide(Kind::Shaders, "fast", 2, "unexpected argument '--console-mode'").unwrap());
    let unknown = "error: unrecognized subcommand 'prepare-shaders'";
    for mode in ["fast", "full"] {
        assert!(decide(Kind::Shaders, mode, 1, unknown).unwrap());
    }
    for kind in [Kind::Play, Kind::Profile] {
        assert!(!decide(kind, "full", 1, unknown).unwrap());
    }
    assert!(!decide(Kind::Shaders, "full", 0, unknown).unwrap());
    assert!(!decide(Kind::Shaders, "full", 1, "cannot open cache").unwrap());
    let unsupported = "error: unexpected argument '--prepare-mode'";
    assert_eq!(
        decide(Kind::Shaders, "balanced", 1, unsupported)
            .unwrap_err()
            .to_string(),
        "Balanced requires a newer AURA core. Update or choose Fast or Full."
    );
    runner.active.lock().unwrap().cancelled = true;
    for mode in ["fast", "full", "balanced"] {
        assert!(!decide(Kind::Shaders, mode, 1, unknown).unwrap());
    }
}

#[test]
fn launch_and_setup_resolve_the_same_shader_pack() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    let check = |cfg: &Config, expected: &Path| {
        assert_eq!(
            crate::pcsetup::resolve_shader_replace_dir(cfg, root).as_deref(),
            Some(expected)
        );
        for kind in [Kind::Play, Kind::Shaders] {
            let cmd = action(cfg, root, kind, false);
            let pack = cmd
                .get_envs()
                .find(|(key, _)| *key == "LARP_SHADER_REPLACE")
                .unwrap()
                .1;
            assert_eq!(pack, Some(expected.as_os_str()));
        }
    };
    let bundled = root.join("shader-replace");
    check(&config, &bundled);
    config.paths.shader_replace = root.join("custom");
    assert!(crate::pcsetup::resolve_shader_replace_dir(&config, root).is_none());
    for kind in [Kind::Play, Kind::Shaders] {
        assert!(prepare_command(&config, root, kind).is_err());
    }
    fs::create_dir(&config.paths.shader_replace).unwrap();
    check(&config, &config.paths.shader_replace);
    config.paths.shader_replace.clear();
    fs::remove_dir(bundled).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    check(&config, &source);
}

#[test]
fn explicit_profile_and_play_probe_have_different_guards_and_environments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.launch.dlss_preset = "K".into();
    config.launch.dlss_int8 = "m-int8".into();
    for vendor in [None, Some(0x1002), Some(0x8086)] {
        assert!(configure_for_vendor(&mut config.clone(), Kind::Profile, vendor).is_err());
        for kind in [Kind::Play, Kind::Shaders] {
            let mut effective = config.clone();
            assert!(!configure_for_vendor(&mut effective, kind, vendor).unwrap());
            assert!(!effective.launch.use_mfg_unlocker);
            assert_eq!(effective.launch.dlss_preset, "default");
            assert_eq!(effective.launch.dlss_int8, "off");
        }
    }
    for kind in [Kind::Play, Kind::Shaders, Kind::Profile] {
        let mut effective = config.clone();
        assert!(configure_for_vendor(&mut effective, kind, Some(0x10de)).unwrap());
        assert_eq!(effective, config);
    }
    config.paths.game_dir.clear();
    assert_command(&action(&config, root, Kind::Profile, false), root, &["nvprofile"]);
    assert!(!config.paths.cache_dir.exists());
    let exe = &config.paths.larp_exe;
    for name in [None, Some("GeForce RTX"), Some("AMD Radeon")] {
        assert!(nvprofile_probe(name, exe, root).is_none());
    }
    let probe = nvprofile_probe(Some("nViDiA GeForce"), exe, root).unwrap();
    assert_command(&probe, root, &["nvprofile"]);
    assert_eq!(probe.get_envs().count(), 0);
    assert!(nvprofile_probe(Some("NVIDIA"), &root.join("missing.exe"), root).is_none());
}

#[test]
fn environment_builder_replaces_managed_values() {
    isolated(
        |child, _| {
            for key in MANAGED_LARP_ENV_KEYS
                .iter()
                .copied()
                .chain(SETTINGS.iter().filter_map(|def| def.env))
            {
                child.env(key, "stale");
            }
            for key in ["D3D12_DRED", "DUALSENSE", "DS_SDL", "FUTURE_OVERRIDE"] {
                child.env(format!("LARP_{key}"), "override");
            }
        },
        |root| {
            let mut config = fixture(root);
            for (kind, mode, translate) in [
                (Kind::Play, "full", false),
                (Kind::Shaders, "full", false),
                (Kind::Shaders, "fast", false),
                (Kind::Shaders, "balanced", false),
                (Kind::Shaders, "full", true),
                (Kind::Shaders, "fast", true),
                (Kind::Profile, "full", false),
            ] {
                config.launch.prepare_mode = mode.into();
                let mut child = prepare_command_for_gpu(
                    &config,
                    root,
                    kind,
                    None,
                    || Some("ampere".into()),
                )
                .unwrap();
                append_action_args(&mut child, &config, kind, translate);
                assert_environment_contract(&child, &config, root, kind, true, None);

            }
        },
    );
}

#[test]
fn aura_environment_keys_are_managed() {
    let mut launch = Config::default().launch;
    launch.aura_ray_tracing = "full".into();
    launch.aura_interior_light = false;
    launch.aura_auto_detail = true;
    launch.aura_keep_small = true;
    for (key, _) in environment::aura_env(&launch) {
        assert!(MANAGED_LARP_ENV_KEYS.contains(&key));
    }
}

#[test]
fn process_status_and_batched_log_payloads() {
    let mut status = Status {
        kind: Kind::Shaders,
        active: true,
        message: "Preparing".into(),
        done: Some(1),
        total: Some(4),
        failed: false,
        cancelled: false,
        startup_error: None,
        crash: None,
    };
    assert_eq!(
        to_value(&status).unwrap(),
        json!({
            "kind": "shaders", "active": true, "message": "Preparing", "done": 1, "total": 4,
            "failed": false, "cancelled": false, "startupError": null, "crash": null
        })
    );
    status.kind = Kind::Play;
    status.active = false;
    status.message = "Failed".into();
    status.done = None;
    status.total = None;
    status.failed = true;
    for (error, wire) in [
        (StartupError::Agility, json!("agility")),
        (StartupError::EnhancedBarriers, json!("enhancedBarriers")),
        (StartupError::GameBuild, json!("gameBuild")),
        (
            StartupError::D3d12(0x80004005),
            json!({"d3d12": 2147500037_u32}),
        ),
    ] {
        status.startup_error = Some(error);
        assert_eq!(
            to_value(&status).unwrap(),
            json!({
                "kind": "play", "active": false, "message": "Failed", "done": null, "total": null,
                "failed": true, "cancelled": false, "startupError": wire, "crash": null
            })
        );
    }
    assert_eq!(to_value(Kind::Profile).unwrap(), "profile");
    let lines = [
        Line {
            source: "launcher",
            text: "Starting".into(),
        },
        Line {
            source: "stdout",
            text: "1/2".into(),
        },
        Line {
            source: "stderr",
            text: "warning".into(),
        },
    ];
    assert_eq!(
        to_value(&lines[..]).unwrap(),
        json!([
            {"source": "launcher", "text": "Starting"},
            {"source": "stdout", "text": "1/2"},
            {"source": "stderr", "text": "warning"}
        ])
    );
}
