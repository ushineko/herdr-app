use std::process::Command;

#[test]
#[ignore = "requires a native desktop; run cargo test --test commands check_keeps_shared_state_transient -- --ignored"]
fn check_keeps_shared_state_transient() {
    let root = std::env::temp_dir().join(format!("herdr-check-shared-{}", std::process::id()));
    let home = root.join("home");
    let module = root.join("mod");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("main.js"), r#"
import { View, div } from "gpui-kit";
import { shared, setShared } from "herdr";
export default class Probe extends View {
  init() {
    if (shared("sentinel") !== null) throw new Error("read desktop state");
    setShared("probe", "x".repeat(1000000));
    if (shared("probe").length !== 1000000) throw new Error("shared round trip failed");
  }
  render() { return div(); }
}
"#).unwrap();
    let path = home.join("shared.json");
    for original in [Some("{\"sentinel\":true}"), Some("broken json"), None] {
        if let Some(text) = original { std::fs::write(&path, text).unwrap(); }
        let output = Command::new(env!("CARGO_BIN_EXE_herdr-app"))
            .arg("check").arg(&module)
            .env("HERDR_APP_HOME", &home)
            .env("HC_SESSION", format!("check-shared-{}", std::process::id()))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_STATE_HOME", root.join("state"))
            .env("APPDATA", root.join("appdata"))
            .env_remove("HC_TERMINAL_ID").env_remove("HC_TERMINAL_SOCKET").env_remove("HC_SCOPE")
            .output().unwrap();
        assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), original);
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), usize::from(original.is_some()));
        if original.is_some() { std::fs::remove_file(&path).unwrap(); }
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn commands_need_no_window_or_app_home() {
    let home = std::env::temp_dir().join(format!(
        "herdr-app-commands-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
    ));
    let output = Command::new(env!("CARGO_BIN_EXE_herdr-app"))
        .arg("commands")
        .env("HERDR_APP_HOME", &home)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let commands: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let commands = commands.as_array().unwrap();
    assert!(!commands.is_empty());
    assert!(commands.iter().any(|c| c["name"] == "pane.split"));
    for command in commands {
        assert!(command["name"].is_string());
        assert!(command["about"].is_string());
        assert!(command["args"].is_array());
    }
    assert!(!home.exists(), "listing commands must not initialize an app home");
}

#[test]
#[ignore = "requires a native desktop; run cargo test --test commands app_drops_hc_terminal_identity -- --ignored"]
fn app_drops_hc_terminal_identity() {
    // Started from a shell in an hc terminal, the app and what its mods run
    // must not speak as that terminal, nor be swept with it.
    let root = std::env::temp_dir().join(format!("herdr-check-hc-env-{}", std::process::id()));
    let (home, module, out) = (root.join("home"), root.join("mod"), root.join("env.txt"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("main.js"), format!(r#"
import {{ View, div }} from "gpui-kit";
import {{ exec }} from "herdr";
export default class Probe extends View {{
  init() {{ exec("sh", ["-c", 'env > "$1"', "sh", {out:?}]); }}
  render() {{ return div(); }}
}}
"#, out = out.display().to_string())).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_herdr-app"))
        .arg("check").arg(&module)
        .env("HERDR_APP_HOME", &home)
        .env("HC_SESSION", format!("check-hc-env-{}", std::process::id()))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("APPDATA", root.join("appdata"))
        .env("HC_TERMINAL_ID", "t9").env("HC_TERMINAL_SOCKET", root.join("x.sock"))
        .env("HC_SCOPE", "1-abc").env("HC_RUNTIME", "1").env("HERDR_ENV_PROBE", "kept")
        .output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let mut env = String::new();
    for _ in 0..50 {
        env = std::fs::read_to_string(&out).unwrap_or_default();
        if env.contains("HERDR_ENV_PROBE=") { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(env.contains("HERDR_ENV_PROBE=kept"), "the mod's program didn't run, or got no environment: {env}");
    for name in ["HC_TERMINAL_ID", "HC_TERMINAL_SOCKET", "HC_SCOPE", "HC_RUNTIME"] {
        assert!(!env.lines().any(|l| l.starts_with(&format!("{name}="))), "{name} reached the mod's program");
    }
    std::fs::remove_dir_all(root).unwrap();
}
