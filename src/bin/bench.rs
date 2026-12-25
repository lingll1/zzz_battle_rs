//! 对照基准：在真实 1080p 战斗截图上跑与 baseline_py.py 相同的 7 组工作负载，输出 JSON。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};
use zzz_battle_rs::audio::AudioDodge;
use zzz_battle_rs::color;
use zzz_battle_rs::img::Rgb;
use zzz_battle_rs::tm::{self, Blackout};

struct Cli {
    fixtures: PathBuf,
    mods: PathBuf,
    reps: usize,
    out: Option<PathBuf>,
}

fn parse_args() -> Cli {
    let mut c = Cli {
        fixtures: PathBuf::from(r"D:\a\zzz_battle_rs\fixtures"),
        mods: PathBuf::from(r"D:\a\mods"),
        reps: 60,
        out: None,
    };
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--fixtures" => {
                c.fixtures = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--mods" => {
                c.mods = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--reps" => {
                c.reps = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--out" => {
                c.out = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            other => panic!("未知参数 {other}"),
        }
        i += 1;
    }
    c
}

/// 读模板 raw（RGB）与 mask（灰度值向量）。mask.png 可能是灰度或三通道，这里只用第一个通道。
fn load_template(battle: &Path, tid: &str) -> (Rgb, Vec<u8>) {
    let raw = Rgb::load_png(battle.join(tid).join("raw.png"));
    let mask_rgb = Rgb::load_png(battle.join(tid).join("mask.png"));
    let mask: Vec<u8> = mask_rgb.data.chunks_exact(3).map(|p| p[0]).collect();
    (raw, mask)
}

fn bench<F, R>(reps: usize, mut f: F) -> (f64, f64)
where
    F: FnMut() -> R,
{
    f();
    f();
    let mut ts: Vec<f64> = Vec::with_capacity(reps);
    for _ in 0..reps {
        let t0 = Instant::now();
        let r = f();
        ts.push(t0.elapsed().as_nanos() as f64 / 1000.0);
        std::hint::black_box(r);
    }
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = ts[ts.len() / 2];
    (med, ts[0])
}

fn avatar_dirs(battle: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(battle)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with(prefix))
        .collect();
    names.sort();
    names
}

struct PrepAvatar {
    tid: String,
    raw: Rgb,
    mask: Vec<u8>,
    bo: Option<Blackout>,
    width: usize,
}

fn run_avatar_suite(
    frame: &Rgb,
    battle: &Path,
    prefix: &str,
    rect: (usize, usize, usize, usize),
    reps: usize,
    back_slot_one: bool,
) -> Value {
    let roi = frame.crop(rect.0, rect.1, rect.2, rect.3);
    let mut prepared: Vec<PrepAvatar> = Vec::new();
    for tid in avatar_dirs(battle, prefix) {
        let (raw, mask) = load_template(battle, &tid);
        let bo = tm::build_blackout(&raw, Some(&mask));
        prepared.push(PrepAvatar { width: raw.w, tid, raw, bo, mask });
    }
    let mut best_tid = String::new();
    let mut best_score = f64::NAN;
    let mut scores = serde_json::Map::new();
    let mut n = 0usize;
    let (med, min) = bench(reps, || {
        scores.clear();
        best_score = f64::NAN;
        best_tid.clear();
        n = 0;
        for p in &prepared {
            let score = match &p.bo {
                Some(bo) => {
                    let pos = if back_slot_one {
                        Some((9usize, 10usize))
                    } else {
                        match p.width {
                            134 => Some((24usize, 10usize)),
                            150 => Some((10usize, 10usize)),
                            _ => None,
                        }
                    };
                    match pos {
                        Some(pos) => tm::match_blackout_at(&roi, bo, pos),
                        None => continue,
                    }
                }
                None => tm::match_ccoeff_normed_rgb_masked(&roi, &p.raw, &p.mask).map(|m| m.score),
            };
            if let Some(s) = score {
                if s.is_finite() {
                    n += 1;
                    scores.insert(p.tid.clone(), json!((s * 1e6).round() / 1e6));
                    if s > best_score || best_tid.is_empty() {
                        best_score = s;
                        best_tid = p.tid.clone();
                    }
                }
            }
        }
        // 中间分数表也在最后重跑一次（闭包返回时才写文件）
        (n, best_tid.clone(), best_score)
    });
    // 重新跑一次拿到完整分数表（bench 的闭包在内部已清空 scores，这里独立再算）
    let mut final_scores = serde_json::Map::new();
    let mut final_best = (String::new(), f64::NAN);
    for p in &prepared {
        let score = match &p.bo {
            Some(bo) => {
                let pos = if back_slot_one {
                    Some((9usize, 10usize))
                } else {
                    match p.width {
                        134 => Some((24usize, 10usize)),
                        150 => Some((10usize, 10usize)),
                        _ => None,
                    }
                };
                match pos {
                    Some(pos) => tm::match_blackout_at(&roi, bo, pos),
                    None => continue,
                }
            }
            None => tm::match_ccoeff_normed_rgb_masked(&roi, &p.raw, &p.mask).map(|m| m.score),
        };
        if let Some(s) = score {
            if s.is_finite() {
                final_scores.insert(p.tid.clone(), json!((s * 1e6).round() / 1e6));
                if final_best.0.is_empty() || s > final_best.1 {
                    final_best = (p.tid.clone(), s);
                }
            }
        }
    }
    json!({
        "median_us": med.round(),
        "min_us": min.round(),
        "result": {"n": n, "best_tid": final_best.0, "best_score": final_best.1, "scores": final_scores}
    })
}

fn main() {
    let cli = parse_args();
    let battle = cli.mods.join("assets").join("template").join("battle");
    let frame = Rgb::load_png(cli.fixtures.join("battle_frame.png"));
    let frame_gray = frame.gray_cv2();
    let mut cases = serde_json::Map::new();

    // 1. 普攻按钮可用性：彩色 + 掩码滑窗
    {
        let roi = frame.crop(1403, 916, 1505, 1017);
        let (raw, mask) = load_template(&battle, "btn_normal_attack");
        let (med, min) = bench(cli.reps, || {
            tm::match_ccoeff_normed_rgb_masked(&roi, &raw, &mask).map(|m| m.score)
        });
        let score = tm::match_ccoeff_normed_rgb_masked(&roi, &raw, &mask).map(|m| m.score);
        cases.insert(
            "btn_normal_attack".into(),
            json!({"median_us": med.round(), "min_us": min.round(), "result": score}),
        );
    }

    // 2. 按键禁用：灰度 + 掩码滑窗
    for (name, tid, rect) in [
        ("btn_ban_normal_attack", "btn_ban_normal_attack", (1403usize, 916usize, 1505usize, 1017usize)),
        ("btn_ban_ultimate", "btn_ban_ultimate", (1728, 778, 1826, 876)),
    ] {
        let part = frame_gray.crop(rect.0, rect.1, rect.2, rect.3);
        let (raw, mask) = load_template(&battle, tid);
        let tg = raw.gray_cv2();
        let (med, min) = bench(cli.reps, || {
            tm::match_ccoeff_normed_gray_masked(&part, &tg, &mask).map(|m| m.score)
        });
        let score = tm::match_ccoeff_normed_gray_masked(&part, &tg, &mask).map(|m| m.score);
        cases.insert(
            name.into(),
            json!({"median_us": med.round(), "min_us": min.round(), "result": score}),
        );
    }

    // 3. 连携条红像素计数
    {
        let line = frame.crop(813, 889, 1098, 890);
        let (med, min) = bench(cli.reps, || color::chain_red_count(&line));
        cases.insert(
            "chain_bar_red".into(),
            json!({"median_us": med.round(), "min_us": min.round(), "result": color::chain_red_count(&line)}),
        );
    }

    // 4. 后援可切换
    {
        let mark = frame.crop(1658, 891, 1661, 897);
        let grayarea = frame.crop(1660, 860, 1681, 862);
        let (med, min) = bench(cli.reps, || color::switch_backup_ready(&mark, &grayarea));
        cases.insert(
            "switch_backup".into(),
            json!({
                "median_us": med.round(), "min_us": min.round(),
                "result": {
                    "mark_black": color::backup_mark_black(&mark),
                    "ready": color::switch_backup_ready(&mark, &grayarea)
                }
            }),
        );
    }

    // 5. 战斗头像涂黑固定落位，全量 98 个候选
    cases.insert(
        "avatar_front_all".into(),
        run_avatar_suite(&frame, &battle, "avatar_1_", (104, 40, 274, 110), 5, false),
    );
    cases.insert(
        "avatar_back_all".into(),
        run_avatar_suite(&frame, &battle, "avatar_2_", (594, 40, 697, 91), 5, true),
    );

    // 6. 连携头像带掩码滑窗，全量 98 个候选
    {
        let chain_roi = frame.crop(479, 828, 597, 946);
        let mut prepared = Vec::new();
        for tid in avatar_dirs(&battle, "avatar_chain_") {
            let (raw, mask) = load_template(&battle, &tid);
            prepared.push((tid, raw, mask));
        }
        let run = |prepared: &Vec<(String, Rgb, Vec<u8>)>| -> (usize, String, f64) {
            let mut best = (String::new(), -2.0f64);
            let mut n = 0;
            for (tid, raw, mask) in prepared {
                if raw.w > chain_roi.w || raw.h > chain_roi.h {
                    continue;
                }
                if let Some(m) = tm::match_ccoeff_normed_rgb_masked(&chain_roi, raw, mask) {
                    n += 1;
                    if m.score > best.1 {
                        best = (tid.clone(), m.score);
                    }
                }
            }
            (n, best.0, best.1)
        };
        let (med, min) = bench(3, || run(&prepared));
        let (n, best_tid, best_score) = run(&prepared);
        cases.insert(
            "chain_avatar_slide".into(),
            json!({
                "median_us": med.round(), "min_us": min.round(),
                "result": {"n": n, "best_tid": best_tid, "best_score": best_score}
            }),
        );
    }

    // 7. 声音闪避
    let audio_dir = cli.fixtures.join("audio");
    let meta: Value = serde_json::from_str(&fs::read_to_string(audio_dir.join("meta.json")).unwrap()).unwrap();
    let templates: Vec<Vec<f64>> = serde_json::from_str(&fs::read_to_string(audio_dir.join("templates.json")).unwrap()).unwrap();
    let windows: BTreeMap<String, Vec<f64>> =
        serde_json::from_str(&fs::read_to_string(audio_dir.join("windows.json")).unwrap()).unwrap();
    let arr = |v: &Value| -> Vec<f64> { v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    let fixed5 = |v: &Value| -> [f64; 5] {
        let a = arr(v);
        [a[0], a[1], a[2], a[3], a[4]]
    };
    let fixed4 = |v: &Value| -> [f64; 4] {
        let a = arr(v);
        [a[0], a[1], a[2], a[3]]
    };
    let masks: Vec<(usize, usize)> = meta["masks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m[0].as_u64().unwrap() as usize, m[1].as_u64().unwrap() as usize))
        .collect();
    let mut dodge = AudioDodge::new(
        fixed5(&meta["b"]),
        fixed5(&meta["a"]),
        fixed4(&meta["zi"]),
        meta["window"].as_u64().unwrap() as usize,
        meta["fft_size"].as_u64().unwrap() as usize,
        masks,
        arr(&meta["denom"]),
        &templates,
    );
    let mut audio_out = serde_json::Map::new();
    for (name, y) in &windows {
        let corr = dodge.get_max_corr(y);
        audio_out.insert(name.clone(), json!(corr.to_vec()));
    }
    let sample = &windows["t2_noisy"];
    let (med, min) = bench(60, || dodge.get_max_corr(sample));
    // 子阶段耗时：只做 filtfilt；滤波 + 标准化
    let (med_filt, _) = bench(60, || dodge.filtfilt(sample));
    let (med_full_match, _) = bench(60, || dodge.detect(sample, 0.1));
    cases.insert(
        "audio_get_max_corr".into(),
        json!({
            "median_us": med.round(), "min_us": min.round(),
            "filtfilt_only_us": med_filt.round(),
            "detect_us": med_full_match.round(),
            "result": dodge.get_max_corr(sample).to_vec(),
            "windows": audio_out
        }),
    );

    let report = json!({"cases": cases});
    let text = serde_json::to_string_pretty(&report).unwrap();
    if let Some(out) = &cli.out {
        fs::write(out, &text).unwrap();
    }
    // 控制台摘要
    for (k, v) in report["cases"].as_object().unwrap() {
        let med = v["median_us"].as_f64().unwrap_or(0.0);
        let res = &v["result"];
        let short: String = match res {
            Value::Object(o) => {
                let mut parts = Vec::new();
                for key in ["n", "best_tid", "best_score", "ready"] {
                    if let Some(val) = o.get(key) {
                        parts.push(format!("{key}={val}"));
                    }
                }
                parts.join(" ")
            }
            other => other.to_string(),
        };
        println!("{k:24} median={med:>10.1}us  {short}");
    }
}
