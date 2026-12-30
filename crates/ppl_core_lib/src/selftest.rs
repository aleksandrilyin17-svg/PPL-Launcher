//! Complete 11/11 headless `--self-test` verification suite (direct in-process Rust core).

use crate::{
    auth, config::LauncherConfig, config_tune, cosmetics, crypto, discord_rpc, fireworks, lang,
    launcher, mc_accel, optimizer, pack, pepeland, physics, ringbuf, schematics, sysinfo, updater,
    uuid_util, voxel, vulkan_probe,
};
use std::fs;
use std::path::Path;

pub fn run_all_self_tests(out_file: Option<&Path>) -> (bool, String) {
    let mut lines: Vec<String> = Vec::new();
    let mut all_pass = true;
    let saved_ru = lang::is_ru();

    lines.push("=== PPL-Launcher Headless Self-Test (100% Native Rust) ===".into());

    // [1] MicrosoftAuth XBL/XSTS
    let sample_xbl = r#"{"Token":"t","DisplayClaims":{"xui":[{"uhs":"12345"}]}}"#;
    let uhs = auth::parse_xbl_uhs_from_json(sample_xbl);
    let sample_xsts = r#"{"Identity":"0","XErr":2148916233,"Message":"","Redirect":"https://start.ui.xboxlive.com/CreateAccount"}"#;
    lang::set_is_ru(true);
    let xsts_ru = auth::format_xsts_error(sample_xsts);
    lang::set_is_ru(false);
    let xsts_en = auth::format_xsts_error(sample_xsts);
    lang::set_is_ru(saved_ru);
    let ok1 = uhs == "12345"
        && xsts_ru.to_ascii_lowercase().contains("xbox")
        && xsts_en.to_ascii_lowercase().contains("xbox");
    if !ok1 { all_pass = false; }
    lines.push(format!("[1] MicrosoftAuth XBL/XSTS: {}", if ok1 { "PASS" } else { "FAIL" }));
    lines.push(format!("    uhs={}", uhs));
    lines.push(format!("    xsts2148916233(ru)={}", xsts_ru));
    lines.push(format!("    xsts2148916233(en)={}", xsts_en));

    // [2] PackInstaller mrpack
    let mrpack = pack::find_mrpack_path();
    let pack_res = pack::self_test_parse_mrpack(mrpack.as_deref());
    let ok2 = pack_res.starts_with("PASS")
        && pack_res.contains("total=184")
        && pack_res.contains("serverOnlySkipped=4")
        && pack_res.contains("clientFiles=180")
        && pack_res.contains("overrideMods=4");
    if !ok2 { all_pass = false; }
    lines.push(format!("[2] PackInstaller mrpack: {}", if ok2 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", pack_res));

    // [3] GameLauncher dry-run
    let cfg = LauncherConfig::load();
    let dry_run = launcher::build_launch_dry_run_report(&cfg);
    let ok3 = dry_run.starts_with("PASS");
    if !ok3 { all_pass = false; }
    lines.push(format!("[3] GameLauncher dry-run: {}", if ok3 { "PASS" } else { "FAIL" }));
    for l in dry_run.lines() {
        lines.push(format!("    {}", l));
    }

    // [4] Live PepelandChecker SLP ping
    let ping = pepeland::ping_server();
    let ok4 = ping.online;
    if !ok4 { all_pass = false; }
    lines.push(format!("[4] PepelandChecker live ping: {}", if ok4 { "PASS" } else { "FAIL" }));
    lines.push(format!(
        "    host={} online={} players={}/{} pingMs={} version={}{}",
        pepeland::SERVER_HOST,
        ping.online,
        ping.players_online,
        ping.players_max,
        ping.ping_ms,
        ping.version_name,
        if ping.error.is_empty() { String::new() } else { format!(" error={}", ping.error) }
    ));

    // [5] HubCosmetics & Advent
    let cos_res = cosmetics::self_test();
    let ok5 = cos_res.starts_with("PASS");
    if !ok5 { all_pass = false; }
    lines.push(format!("[5] HubCosmetics & Advent: {}", if ok5 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", cos_res));

    // [6] HubSchematics bundled catalog
    let sch_res = schematics::self_test();
    let ok6 = sch_res.starts_with("PASS");
    if !ok6 { all_pass = false; }
    lines.push(format!("[6] HubSchematics catalog: {}", if ok6 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", sch_res));

    // [7] Native Rust Core In-Process Verification (Crypto, Voxel, Physics, Fireworks, Hardware, Vulkan, Horizon 8 Kernels)
    let rust_res = self_test_rust_core_in_process();
    let ok7 = rust_res.starts_with("PASS");
    if !ok7 { all_pass = false; }
    lines.push(format!("[7] Rust Native Core: {}", if ok7 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", rust_res));

    // [8] Auto-Updater
    let upd_res = updater::self_test();
    let ok8 = upd_res.starts_with("PASS");
    if !ok8 { all_pass = false; }
    lines.push(format!("[8] Auto-Updater & Self-Update: {}", if ok8 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", upd_res));

    // [9] MicrosoftAuth Multi-Account DPAPI
    let ma_res = auth::self_test_multi_account();
    let ok9 = ma_res.starts_with("PASS");
    if !ok9 { all_pass = false; }
    lines.push(format!("[9] MicrosoftAuth Multi-Account DPAPI: {}", if ok9 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", ma_res));

    // [10] Discord Rich Presence (Rust IPC)
    let rpc_res = discord_rpc::self_test();
    let ok10 = rpc_res.starts_with("PASS");
    if !ok10 { all_pass = false; }
    lines.push(format!("[10] Discord Rich Presence (Rust IPC): {}", if ok10 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", rpc_res));

    // [11] Hardware-Aware PC Optimizer & Rollback
    let opt_res = optimizer::self_test();
    let ok11 = opt_res.starts_with("PASS");
    if !ok11 { all_pass = false; }
    lines.push(format!("[11] PC Optimizer & Rollback: {}", if ok11 { "PASS" } else { "FAIL" }));
    lines.push(format!("    {}", opt_res));

    lines.push(format!(
        "OVERALL: {}",
        if all_pass { "PASS (11/11)" } else { "FAIL" }
    ));

    let report = lines.join("\n") + "\n";
    if let Some(p) = out_file {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = config_tune::atomic_write_bytes(p, report.as_bytes());
    }
    (all_pass, report)
}

fn self_test_rust_core_in_process() -> String {
    let sha_abc = String::from_utf8_lossy(&crypto::sha256_hex_bytes(b"abc")).into_owned();
    if sha_abc != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" {
        return "FAIL sha256(abc) mismatch".into();
    }

    let uuid = String::from_utf8_lossy(&uuid_util::offline_uuid_v3("Notch")).into_owned();
    if uuid.len() != 36 {
        return "FAIL offline_uuid_v3 len".into();
    }

    let mut phys_state = [0.0f64; 44];
    let mut phys_out = [0.0f64; 82];
    phys_state[1] = -18.0;
    phys_state[2] = -18.0;
    phys_state[3] = -18.0;
    if physics::step_physics_slice(&mut phys_state, 0.02, false, &mut phys_out) != 0 {
        return "FAIL physics step".into();
    }

    let mut fw = fireworks::FireworksEngine::new(42);
    fw.prewarm(1120.0, 680.0);
    fw.step(0.02, 1120.0, 680.0);
    let mut rbuf = [0.0f64; 12 * fireworks::ROCKET_OUT_STRIDE];
    let mut sbuf = [0.0f64; 512 * fireworks::SPARK_OUT_STRIDE];
    let (rc, sc) = fw.pack_output(&mut rbuf, 12, &mut sbuf, 512);
    if rc == 0 && sc == 0 {
        return "FAIL fireworks engine produced 0 particles".into();
    }

    let _ = ringbuf::TELEMETRY_RING.try_push(0xCAFE);
    let _ = ringbuf::TELEMETRY_RING.try_pop();

    // Quick voxel sanity
    let mut px = [0u8; 4 * 4 * 4];
    px[3] = 255;
    voxel::make_opaque_skin_bgra(&mut px);
    if px[7] != 255 {
        return "FAIL voxel opaque".into();
    }

    // Horizon 8 kernels spot-check
    let mut idx_out = [0u32; 6];
    if mc_accel::build_quad_indices(1, 0, &mut idx_out) != 6 {
        return "FAIL Horizon build_quad_indices".into();
    }

    let hw = sysinfo::probe_hardware();
    let vk = vulkan_probe::probe_vulkan_details();
    format!(
        "PASS inProcess=100%Rust cores={} ramMB={} vk={}({}.{},rp12={}) fwRockets={} fwSparks={} horizonOps={}",
        hw.logical_cores,
        hw.total_ram_mb,
        if vk.available != 0 { vk.name_str() } else { "none".into() },
        vk.api_major,
        vk.api_minor,
        vk.renderpearl_ready != 0,
        rc,
        sc,
        mc_accel::total_kernel_ops()
    )
}
