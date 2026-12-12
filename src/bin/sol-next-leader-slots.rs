use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use clap::Parser;
use colored::Colorize;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_VALIDATOR: &str = "2t53LvZfskcpXkdwLaBnfZLbNgyVHPu2BNFpcRBaEBhM";
const DEFAULT_RPC: &str = "https://api.mainnet-beta.solana.com";
/// Nominal slot duration on Solana mainnet (~400 ms)
const SLOT_MS: i64 = 400;

#[derive(Parser)]
#[command(
    name = "sol-next-leader-slots",
    version,
    about = "Show upcoming leader slots and estimated times for a Solana validator"
)]
struct Cli {
    /// Validator identity pubkey
    #[arg(short, long, default_value = DEFAULT_VALIDATOR)]
    validator: String,

    /// Number of upcoming slots to display (ignored with --all)
    #[arg(short = 'n', long, default_value = "20")]
    count: usize,

    /// Solana RPC endpoint URL
    #[arg(short, long, default_value = DEFAULT_RPC)]
    rpc_url: String,

    /// Show all slots in the current epoch (past and upcoming)
    #[arg(long)]
    all: bool,
}

// ── RPC helpers ──────────────────────────────────────────────────────────────

fn rpc_call(url: &str, method: &str, params: Value) -> Result<Value> {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    });

    let response: Value = ureq::post(url)
        .set("Content-Type", "application/json")
        .send_json(body)
        .with_context(|| format!("RPC request '{}' failed", method))?
        .into_json()
        .context("Failed to parse RPC JSON response")?;

    if let Some(err) = response.get("error") {
        anyhow::bail!("RPC error in '{}': {}", method, err);
    }

    Ok(response["result"].clone())
}

/// Walk backwards from `current_slot` to find a slot with a confirmed block
/// time, then return (reference_slot, unix_timestamp). Falls back to the local
/// system clock if no confirmed block is found within 50 slots.
fn get_time_anchor(url: &str, current_slot: u64) -> Result<(u64, i64)> {
    for offset in 0u64..=50 {
        let slot = current_slot.saturating_sub(offset);
        if let Ok(v) = rpc_call(url, "getBlockTime", json!([slot])) {
            if let Some(ts) = v.as_i64() {
                return Ok((slot, ts));
            }
        }
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    Ok((current_slot, now))
}

// ── Formatting helpers ───────────────────────────────────────────────────────

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn format_eta(secs_from_now: i64) -> String {
    if secs_from_now < -5 {
        return "past".to_string();
    }
    let s = secs_from_now.max(0);
    if s < 60 {
        format!("{}s", s)
    } else if s < 3600 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    }
}

// ── Entry point ──────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    let cli = Cli::parse();

    eprintln!("{}", "Fetching epoch info…".dimmed());
    let epoch_info = rpc_call(&cli.rpc_url, "getEpochInfo", json!([]))?;
    let current_slot = epoch_info["absoluteSlot"]
        .as_u64()
        .context("missing absoluteSlot")?;
    let slot_index = epoch_info["slotIndex"]
        .as_u64()
        .context("missing slotIndex")?;
    let slots_in_epoch = epoch_info["slotsInEpoch"]
        .as_u64()
        .context("missing slotsInEpoch")?;
    let epoch = epoch_info["epoch"].as_u64().context("missing epoch")?;
    let epoch_start_slot = current_slot - slot_index;

    eprintln!("{}", "Fetching time anchor…".dimmed());
    let (anchor_slot, anchor_time) = get_time_anchor(&cli.rpc_url, current_slot)?;

    eprintln!("{}", "Fetching leader schedule…".dimmed());
    let schedule = rpc_call(
        &cli.rpc_url,
        "getLeaderSchedule",
        json!([null, { "identity": cli.validator }]),
    )?;

    if schedule.is_null() {
        anyhow::bail!("getLeaderSchedule returned null — epoch may be mid-transition, try again.");
    }

    // getLeaderSchedule returns slot *offsets* from the epoch's first slot.
    let offsets: Vec<u64> = schedule
        .get(&cli.validator)
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_u64()).collect())
        .unwrap_or_default();

    if offsets.is_empty() {
        eprintln!(
            "{}",
            format!(
                "Validator {} has no slots assigned in epoch {}.",
                cli.validator, epoch
            )
            .yellow()
        );
        return Ok(());
    }

    // Convert to absolute slot numbers and sort
    let mut all_slots: Vec<u64> = offsets.iter().map(|&o| epoch_start_slot + o).collect();
    all_slots.sort_unstable();

    let upcoming: Vec<u64> = all_slots
        .iter()
        .filter(|&&s| s >= current_slot)
        .copied()
        .collect();
    let past_count = all_slots.len() - upcoming.len();

    let display: Vec<u64> = if cli.all {
        all_slots.clone()
    } else {
        upcoming.iter().take(cli.count).copied().collect()
    };

    // ── Header ───────────────────────────────────────────────────────────────
    println!();
    println!("  {}", format!("Validator  : {}", cli.validator).bold());
    println!(
        "  {}",
        format!(
            "Epoch      : {}  (slot {}/{}, {:.1}%)",
            epoch,
            slot_index,
            slots_in_epoch,
            100.0 * slot_index as f64 / slots_in_epoch as f64
        )
        .dimmed()
    );
    println!(
        "  {}",
        format!(
            "Epoch slots: {} total  /  {} past  /  {} upcoming",
            all_slots.len(),
            past_count,
            upcoming.len()
        )
        .dimmed()
    );
    println!();

    // ── Table ────────────────────────────────────────────────────────────────
    const COL_SLOT: usize = 14;
    const COL_TIME: usize = 28;
    const COL_ETA: usize = 12;

    println!(
        "  {}",
        format!(
            "{:<COL_SLOT$} {:<COL_TIME$} {:<COL_ETA$}",
            "SLOT", "EST. LOCAL TIME", "ETA"
        )
        .bold()
    );
    println!(
        "  {}",
        "─".repeat(COL_SLOT + COL_TIME + COL_ETA + 2).dimmed()
    );

    let mut prev: Option<u64> = None;
    for &slot in &display {
        // Visual gap between non-consecutive leader groups (Solana assigns
        // slots in groups of 4 consecutive slots per turn).
        if let Some(p) = prev {
            if slot > p + 4 {
                println!();
            }
        }

        let delta_slots = slot as i64 - anchor_slot as i64;
        let est_unix = anchor_time + (delta_slots * SLOT_MS) / 1000;
        let est_dt: DateTime<Local> =
            DateTime::from(UNIX_EPOCH + std::time::Duration::from_secs(est_unix.max(0) as u64));

        let secs_from_now = est_unix - now_unix();
        let is_past = slot < current_slot;
        let is_soon = !is_past && secs_from_now < 60;

        let time_str = est_dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let eta_str = format_eta(secs_from_now);

        let line = format!(
            "  {:<COL_SLOT$} {:<COL_TIME$} {:<COL_ETA$}",
            slot, time_str, eta_str
        );

        if is_past {
            println!("{}", line.dimmed());
        } else if is_soon {
            println!("{}", line.green().bold());
        } else {
            println!("{}", line);
        }

        prev = Some(slot);
    }

    println!(
        "  {}",
        "─".repeat(COL_SLOT + COL_TIME + COL_ETA + 2).dimmed()
    );

    if !cli.all && upcoming.len() > cli.count {
        println!(
            "  {}",
            format!(
                "Showing {}/{} upcoming slots. Use -n <N> or --all to see more.",
                display.len(),
                upcoming.len()
            )
            .dimmed()
        );
    }

    println!();
    Ok(())
}
