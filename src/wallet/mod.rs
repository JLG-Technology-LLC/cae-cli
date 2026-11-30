pub mod auth;
pub mod balance;
pub mod crypto;
pub mod faucet;
pub mod limit;
pub mod profile;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use clap::{Args, Subcommand};
use colored::*;
use serde_json::json;
use std::fmt;
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use zeroize::{Zeroize, Zeroizing};

use profile::{
    backup_local_path, backup_local_profile, backup_profile, load_master_key,
    load_or_create_master_key, load_profile, save_profile, wallet_path, CandidateWalletProfile,
    Network, WalletType, DEFAULT_DAILY_LIMIT_USDC,
};

/// Failures that map to the exit codes in `contracts/wallet-cli-contract.md`.
#[derive(Debug)]
pub enum WalletError {
    /// Exit code 2: spend allowance exceeded in a non-interactive session.
    SpendLimitExceeded(String),
    /// Exit code 3: no wallet has been initialized.
    NoWallet,
    /// Exit code 5: action refused on the current network / wallet type.
    #[allow(dead_code)] // raised by `cae wallet fund` on mainnet
    Refused(String),
}

impl fmt::Display for WalletError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WalletError::SpendLimitExceeded(hint) => {
                write!(f, "Daily spend allowance exceeded. {}", hint)
            }
            WalletError::NoWallet => {
                write!(
                    f,
                    "No wallet found at ~/.cae/wallet.json. Launch Career Asset Engine to auto-sync your app wallet, run `cae wallet import-key` to import an existing key, or run `cae wallet init` to create one."
                )
            }
            WalletError::Refused(msg) => write!(f, "{}", msg),
        }
    }
}

impl std::error::Error for WalletError {}

/// Map an error from a wallet command to its process exit code.
pub fn exit_code(err: &anyhow::Error) -> i32 {
    match err.downcast_ref::<WalletError>() {
        Some(WalletError::SpendLimitExceeded(_)) => 2,
        Some(WalletError::NoWallet) => 3,
        Some(WalletError::Refused(_)) => 5,
        None => 1,
    }
}

#[derive(Subcommand, Debug)]
pub enum WalletCommand {
    /// Initialize a candidate wallet (CDP User Auth by default, `--local` for offline)
    Init(InitArgs),
    /// Re-authenticate or sync an existing CDP user wallet
    Login(LoginArgs),
    /// De-authorize the active CDP session
    Logout {
        #[arg(long)]
        json: bool,
    },
    /// Display wallet status, address, network, and limits
    #[command(visible_alias = "status")]
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Print only the 42-character wallet address
    Address,
    /// Query ETH/USDC balances and available tailoring runs
    Balance(BalanceArgs),
    /// Request testnet tokens on Base Sepolia
    #[command(visible_alias = "faucet")]
    Fund(FundArgs),
    /// Import an existing secp256k1 private key into ~/.cae/wallet.json
    #[command(visible_alias = "import")]
    ImportKey(ImportKeyArgs),
    /// Switch the active default network
    SetNetwork {
        network: Network,
        #[arg(long)]
        json: bool,
    },
    /// View or adjust the daily spend allowance
    Limit {
        #[command(subcommand)]
        action: Option<LimitAction>,
        #[arg(long, global = true)]
        json: bool,
    },
    /// Export the private key of a local-eoa wallet
    ExportKey {
        /// Skip the interactive confirmation prompt
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Generate an offline, device-local wallet instead of using CDP User Auth
    #[arg(long)]
    local: bool,
    /// Default network for the new wallet
    #[arg(long, value_enum, default_value = "base-sepolia")]
    network: Network,
    /// Use terminal email OTP instead of opening a browser
    #[arg(long)]
    no_browser: bool,
    /// Overwrite an existing wallet (the previous file is kept as wallet.json.bak)
    #[arg(long)]
    force: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
pub struct LoginArgs {
    #[arg(long)]
    email: Option<String>,
    #[arg(long)]
    no_browser: bool,
    /// Overwrite an active local-eoa wallet without prompting (kept as wallet.local.bak)
    #[arg(long)]
    pub force: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
pub struct BalanceArgs {
    #[arg(long, value_enum)]
    network: Option<Network>,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
pub struct FundArgs {
    /// Token to request (defaults to usdc)
    #[arg(long, default_value = "usdc")]
    token: String,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
pub struct ImportKeyArgs {
    /// Read hex private key (with or without 0x) from standard input
    #[arg(long)]
    stdin: bool,
    /// Read hex private key from the specified environment variable
    #[arg(long, value_name = "ENV_VAR")]
    private_key_env: Option<String>,
    /// Default network for the imported wallet
    #[arg(long, value_enum, default_value = "base-sepolia")]
    network: Network,
    /// Overwrite an existing wallet (kept as wallet.json.bak)
    #[arg(long)]
    force: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug)]
pub enum LimitAction {
    /// Show the current daily spend allowance
    Get,
    /// Set the daily spend allowance in USDC
    Set { amount: String },
}

pub fn run(command: WalletCommand) -> Result<()> {
    match command {
        WalletCommand::Init(args) => handle_init(args),
        WalletCommand::Login(args) => handle_login(args),
        WalletCommand::Logout { json } => handle_logout(json),
        WalletCommand::Show { json } => handle_show(json),
        WalletCommand::Address => handle_address(),
        WalletCommand::Balance(args) => handle_balance(args),
        WalletCommand::Fund(args) => handle_fund(args),
        WalletCommand::ImportKey(args) => handle_import_key(args),
        WalletCommand::SetNetwork { network, json } => handle_set_network(network, json),
        WalletCommand::Limit { action, json } => handle_limit(action, json),
        WalletCommand::ExportKey { force, json } => handle_export_key(force, json),
    }
}

/// Ask a `[y/N]` question on the terminal. Returns `false` when stdin is not interactive.
pub fn confirm(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    eprint!("{} [y/N]: ", question);
    std::io::stderr().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Return `true` when `url` targets a loopback host (`localhost`, `127.0.0.0/8`, or `::1`).
pub(crate) fn is_loopback_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let normalized = host.strip_suffix('.').unwrap_or(host);
    if normalized.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

/// Format `raw` as `scheme://host[:port]`, stripping userinfo, path, query, and fragment
/// so embedded API keys or credentials are never exposed in error messages or logs.
pub(crate) fn sanitize_url(raw: &str) -> String {
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return "<invalid-url>".to_string();
    };
    let Some(host) = parsed.host_str() else {
        return format!("{}://<redacted>", parsed.scheme());
    };
    match parsed.port() {
        Some(port) => format!("{}://{}:{}", parsed.scheme(), host, port),
        None => format!("{}://{}", parsed.scheme(), host),
    }
}

fn require_profile(path: &Path) -> Result<CandidateWalletProfile> {
    load_profile(path)?.ok_or_else(|| WalletError::NoWallet.into())
}

fn load_with_rollover(path: &Path) -> Result<CandidateWalletProfile> {
    let mut profile = require_profile(path)?;
    if limit::rollover(&mut profile, &limit::today()) {
        save_profile(path, &profile)?;
    }
    Ok(profile)
}

fn status_label(profile: &CandidateWalletProfile) -> &'static str {
    if profile.wallet_type == WalletType::CdpEmbedded && profile.session_ref.is_none() {
        "logged-out"
    } else {
        "active"
    }
}

fn show_json(profile: &CandidateWalletProfile, path: &Path) -> serde_json::Value {
    json!({
        "status": status_label(profile),
        "wallet_type": profile.wallet_type.as_str(),
        "evm_address": profile.evm_address,
        "email": profile.email,
        "network": profile.network.as_str(),
        "created_at": profile.created_at,
        "daily_limit_usdc": profile.daily_limit_usdc,
        "spent_today_usdc": profile.spent_today_usdc,
        "file_path": path.display().to_string(),
    })
}

fn maybe_backup_existing_profile(path: &Path, had_existing: bool, json: bool) -> Result<()> {
    if had_existing {
        let bak = backup_profile(path)?;
        if !json {
            eprintln!(
                "{} Existing wallet backed up to {}",
                "!".yellow().bold(),
                bak.display()
            );
        }
    }
    Ok(())
}

fn encrypt_and_save_local_profile(
    path: &Path,
    private_key_hex: &str,
    evm_address: &str,
    network: Network,
    force: bool,
    json: bool,
) -> Result<CandidateWalletProfile> {
    let had_existing = path.exists();
    if had_existing && !force {
        bail!(
            "A wallet already exists at {}. Re-run with --force to replace it \
             (the current file will be kept as wallet.json.bak).",
            path.display()
        );
    }

    let existing_same_addr = if had_existing {
        load_profile(path)
            .ok()
            .flatten()
            .filter(|prev| prev.evm_address.eq_ignore_ascii_case(evm_address))
    } else {
        None
    };

    let passphrase = std::env::var("CAE_WALLET_PASSPHRASE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(Zeroizing::new);
    let encrypted = match passphrase.as_deref() {
        Some(pass) => crypto::encrypt_private_key_hex(
            private_key_hex,
            evm_address,
            crypto::WrappingKey::Passphrase(pass.as_str()),
        )?,
        None => {
            let master = load_or_create_master_key(path)?;
            crypto::encrypt_private_key_hex(
                private_key_hex,
                evm_address,
                crypto::WrappingKey::MasterKey(&master),
            )?
        }
    };
    drop(passphrase);

    let (created_at, daily_limit_usdc, spent_today_usdc, last_spend_date) = match existing_same_addr
    {
        Some(prev) => (
            prev.created_at.clone(),
            prev.daily_limit_usdc,
            prev.spent_today_usdc,
            prev.last_spend_date.clone(),
        ),
        None => (
            Utc::now().to_rfc3339(),
            DEFAULT_DAILY_LIMIT_USDC,
            0.0,
            limit::today(),
        ),
    };

    let profile = CandidateWalletProfile {
        wallet_type: WalletType::LocalEoa,
        evm_address: evm_address.to_string(),
        email: None,
        network,
        created_at,
        session_ref: None,
        encrypted_privkey: Some(encrypted),
        daily_limit_usdc,
        spent_today_usdc,
        last_spend_date,
    };

    maybe_backup_existing_profile(path, had_existing, json)?;
    save_profile(path, &profile)?;
    Ok(profile)
}

fn read_import_private_key(args: &ImportKeyArgs) -> Result<Zeroizing<String>> {
    if let Some(ref var_name) = args.private_key_env {
        let val = std::env::var(var_name)
            .with_context(|| format!("Environment variable '{}' is not set", var_name))?;
        let trimmed = Zeroizing::new(val.trim().to_string());
        if trimmed.is_empty() {
            bail!("Environment variable '{}' is empty.", var_name);
        }
        return Ok(trimmed);
    }

    if args.stdin {
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .context("Reading private key from stdin")?;
        let trimmed = Zeroizing::new(line.trim().to_string());
        line.zeroize();
        if trimmed.is_empty() {
            bail!("No private key received on stdin.");
        }
        return Ok(trimmed);
    }

    if std::io::stdin().is_terminal() && !args.json {
        eprint!("Enter private key (hex): ");
        std::io::stderr().flush()?;
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        let trimmed = Zeroizing::new(line.trim().to_string());
        line.zeroize();
        if trimmed.is_empty() {
            bail!("No private key entered.");
        }
        return Ok(trimmed);
    }

    bail!("Private key input required: pass --stdin or --private-key-env <ENV_VAR>.");
}

// -----------------------------------------------------------------------------
// init / import-key
// -----------------------------------------------------------------------------
fn handle_import_key(args: ImportKeyArgs) -> Result<()> {
    let path = wallet_path()?;
    if path.exists() && !args.force {
        bail!(
            "A wallet already exists at {}. Re-run with --force to replace it \
             (the current file will be kept as wallet.json.bak).",
            path.display()
        );
    }

    let raw_key = read_import_private_key(&args)?;
    let normalized_hex = Zeroizing::new(raw_key.trim().trim_start_matches("0x").to_string());
    let address = crypto::address_from_private_key_hex(normalized_hex.as_str())?;

    let profile = encrypt_and_save_local_profile(
        &path,
        normalized_hex.as_str(),
        &address,
        args.network,
        args.force,
        args.json,
    )?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&show_json(&profile, &path))?
        );
    } else {
        println!(
            "{} Imported private key into local wallet",
            "✔".green().bold()
        );
        print_profile(&profile, &path);
    }
    Ok(())
}

fn handle_init(args: InitArgs) -> Result<()> {
    let path = wallet_path()?;
    let had_existing = path.exists();
    if had_existing && !args.force {
        bail!(
            "A wallet already exists at {}. Re-run with --force to replace it \
             (the current file will be kept as wallet.json.bak).",
            path.display()
        );
    }

    if args.local {
        let key = crypto::generate_local_key()?;
        let profile = encrypt_and_save_local_profile(
            &path,
            key.private_key_hex.as_str(),
            &key.address,
            args.network,
            args.force,
            args.json,
        )?;
        drop(key.private_key_hex);

        if args.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&show_json(&profile, &path))?
            );
        } else {
            println!("{} Local wallet created", "✔".green().bold());
            print_profile(&profile, &path);
        }
        return Ok(());
    }

    // Default: CDP User Auth
    let auth_res = auth::authenticate_user(None, args.no_browser, args.json)?;
    let profile = CandidateWalletProfile {
        wallet_type: WalletType::CdpEmbedded,
        evm_address: auth_res.evm_address,
        email: Some(auth_res.email),
        network: args.network,
        created_at: Utc::now().to_rfc3339(),
        session_ref: Some(auth_res.session_ref),
        encrypted_privkey: None,
        daily_limit_usdc: DEFAULT_DAILY_LIMIT_USDC,
        spent_today_usdc: 0.0,
        last_spend_date: limit::today(),
    };
    maybe_backup_existing_profile(&path, had_existing, args.json)?;
    save_profile(&path, &profile)?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&show_json(&profile, &path))?
        );
    } else {
        println!("{} CDP Candidate wallet initialized", "✔".green().bold());
        print_profile(&profile, &path);
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// login
// -----------------------------------------------------------------------------
fn handle_login(args: LoginArgs) -> Result<()> {
    let path = wallet_path()?;
    let existing = load_profile(&path)?;

    let replacing_local = matches!(
        existing.as_ref(),
        Some(p) if p.wallet_type == WalletType::LocalEoa
    );
    if let Some(ref prev) = existing {
        if prev.wallet_type == WalletType::LocalEoa && !args.force {
            if args.json || !std::io::stdin().is_terminal() {
                bail!(
                    "Local wallet ({}) is active. Re-run with --force to back it up to {} and link a CDP cloud account.",
                    prev.evm_address,
                    backup_local_path(&path).display()
                );
            }
            let prompt = format!(
                "Local wallet ({}) is active. Link CDP cloud account? Existing local key will be backed up to {}",
                prev.evm_address,
                backup_local_path(&path).display()
            );
            if !confirm(&prompt)? {
                bail!(
                    "Login cancelled. Existing local wallet was kept (pass --force to overwrite non-interactively)."
                );
            }
        }
    }

    let auth_res = auth::authenticate_user(args.email, args.no_browser, args.json)?;
    let (network, daily_limit, spent_today, last_spend) = match existing.as_ref() {
        Some(p) => (
            p.network,
            p.daily_limit_usdc,
            p.spent_today_usdc,
            p.last_spend_date.clone(),
        ),
        None => (
            Network::BaseSepolia,
            DEFAULT_DAILY_LIMIT_USDC,
            0.0,
            limit::today(),
        ),
    };
    drop(existing);

    let profile = CandidateWalletProfile {
        wallet_type: WalletType::CdpEmbedded,
        evm_address: auth_res.evm_address,
        email: Some(auth_res.email),
        network,
        created_at: Utc::now().to_rfc3339(),
        session_ref: Some(auth_res.session_ref),
        encrypted_privkey: None,
        daily_limit_usdc: daily_limit,
        spent_today_usdc: spent_today,
        last_spend_date: last_spend,
    };
    if replacing_local {
        let local_bak = backup_local_profile(&path)?;
        if !args.json {
            eprintln!(
                "{} Local wallet backed up to {}",
                "!".yellow().bold(),
                local_bak.display()
            );
        }
    }
    save_profile(&path, &profile)?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&show_json(&profile, &path))?
        );
    } else {
        println!("{} CDP Candidate wallet logged in", "✔".green().bold());
        print_profile(&profile, &path);
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// show / address
// -----------------------------------------------------------------------------
fn print_profile(profile: &CandidateWalletProfile, path: &Path) {
    println!("Active Wallet: {}", profile.evm_address.cyan());
    println!("Type:          {}", profile.wallet_type.as_str());
    if let Some(email) = &profile.email {
        println!("Email:         {}", email);
    }
    println!("Network:       {}", profile.network.as_str());
    println!(
        "Daily Limit:   ${:.2} USDC (spent today: ${:.2})",
        profile.daily_limit_usdc, profile.spent_today_usdc
    );
    println!("Created:       {}", profile.created_at.dimmed());
    println!("Storage:       {}", path.display().to_string().dimmed());
    if status_label(profile) == "logged-out" {
        println!(
            "{} Logged out of CDP. Run `cae wallet login` to refresh your session.",
            "!".yellow().bold()
        );
    }
}

fn handle_show(json_output: bool) -> Result<()> {
    let path = wallet_path()?;
    let profile = load_with_rollover(&path)?;
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&show_json(&profile, &path))?
        );
    } else {
        print_profile(&profile, &path);
    }
    Ok(())
}

fn handle_address() -> Result<()> {
    let profile = require_profile(&wallet_path()?)?;
    println!("{}", profile.evm_address);
    Ok(())
}

// -----------------------------------------------------------------------------
// balance
// -----------------------------------------------------------------------------
fn handle_balance(args: BalanceArgs) -> Result<()> {
    let path = wallet_path()?;
    let profile = load_with_rollover(&path)?;
    let network = args.network.unwrap_or(profile.network);

    let (eth_raw, usdc_raw) =
        balance::fetch_balances(network, &profile.evm_address).with_context(|| {
            format!(
                "Could not read balances for {} on {}. Cached address: {}. \
                 Check your network connection and try again.",
                profile.evm_address,
                network.as_str(),
                profile.evm_address
            )
        })?;

    let summary = balance::BalanceSummary {
        wallet_address: profile.evm_address.clone(),
        network,
        eth_raw,
        usdc_raw,
        tailoring_runs: balance::tailoring_runs(usdc_raw),
        daily_limit_usdc: profile.daily_limit_usdc,
        spent_today_usdc: profile.spent_today_usdc,
        daily_remaining_usdc: limit::remaining(&profile),
    };

    if args.json {
        println!("{}", serde_json::to_string_pretty(&summary.to_json())?);
    } else {
        println!(
            "Network: {} (Chain ID: {})",
            network.display_name(),
            network.chain_id()
        );
        println!("Wallet:  {}", summary.wallet_address.cyan());
        println!("{}", "-".repeat(40));
        println!("ETH:     {:.4} ETH", summary.eth());
        println!("USDC:    {:.2} USDC", summary.usdc());
        println!(
            "Tailoring Capacity: {} runs (${:.2} USDC per run)",
            summary.tailoring_runs,
            balance::COST_PER_RUN_USDC
        );
        println!(
            "Daily allowance remaining: ${:.2} USDC",
            summary.daily_remaining_usdc
        );
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// fund
// -----------------------------------------------------------------------------
fn handle_fund(args: FundArgs) -> Result<()> {
    let path = wallet_path()?;
    let profile = require_profile(&path)?;

    if profile.network == Network::Base {
        return Err(WalletError::Refused(
            "Faucets are only available on testnets. Current network is Base Mainnet. \
             Switch using `cae wallet set-network base-sepolia`."
                .to_string(),
        )
        .into());
    }

    if !args.json {
        println!(
            "Requesting testnet {} from CDP Faucet on Base Sepolia...",
            args.token.to_ascii_uppercase()
        );
    }

    let receipt = faucet::request_faucet(profile.network, &profile.evm_address, &args.token)?;

    if args.json {
        println!("{}", serde_json::to_string_pretty(&receipt)?);
    } else {
        faucet::print_faucet_receipt(&receipt);
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// logout / set-network / limit / export-key
// -----------------------------------------------------------------------------
fn handle_logout(json_output: bool) -> Result<()> {
    let path = wallet_path()?;
    let mut profile = require_profile(&path)?;
    if profile.wallet_type != WalletType::CdpEmbedded {
        bail!("The active wallet is a local-eoa wallet; there is no CDP session to log out of.");
    }
    let had_session = profile.session_ref.is_some();
    if let Some(mut session) = profile.session_ref.take() {
        session.zeroize();
    }
    save_profile(&path, &profile)?;

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "status": "logged-out",
                "session_cleared": had_session,
                "evm_address": profile.evm_address,
            }))?
        );
    } else if had_session {
        println!(
            "{} CDP session cleared from local storage.",
            "✔".green().bold()
        );
    } else {
        println!("No active CDP session was stored.");
    }
    Ok(())
}

fn handle_set_network(network: Network, json_output: bool) -> Result<()> {
    let path = wallet_path()?;
    let mut profile = require_profile(&path)?;
    profile.network = network;
    save_profile(&path, &profile)?;

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "network": network.as_str(),
                "chain_id": network.chain_id(),
            }))?
        );
    } else {
        println!(
            "Active network updated to: {} ({})",
            network.as_str(),
            network.display_name()
        );
    }
    Ok(())
}

fn handle_limit(action: Option<LimitAction>, json_output: bool) -> Result<()> {
    let path = wallet_path()?;
    let mut profile = load_with_rollover(&path)?;

    let updated = match action {
        None | Some(LimitAction::Get) => false,
        Some(LimitAction::Set { amount }) => {
            profile.daily_limit_usdc = limit::parse_limit(&amount)?;
            save_profile(&path, &profile)?;
            true
        }
    };

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "daily_limit_usdc": profile.daily_limit_usdc,
                "spent_today_usdc": profile.spent_today_usdc,
                "daily_remaining_usdc": limit::remaining(&profile),
                "updated": updated,
            }))?
        );
    } else if updated {
        println!(
            "Daily spend allowance updated to ${:.2} USDC.",
            profile.daily_limit_usdc
        );
    } else {
        println!(
            "Daily spend allowance: ${:.2} USDC (Spent today: ${:.2} USDC)",
            profile.daily_limit_usdc, profile.spent_today_usdc
        );
    }
    Ok(())
}

fn handle_export_key(force: bool, json_output: bool) -> Result<()> {
    let path = wallet_path()?;
    let profile = require_profile(&path)?;

    if profile.wallet_type == WalletType::CdpEmbedded {
        bail!(
            "This is a cdp-embedded wallet: its keys are held in Coinbase's secure enclave \
             and cannot be exported."
        );
    }
    let stored = profile
        .encrypted_privkey
        .as_deref()
        .context("Wallet file has no private key to export")?;
    let decrypted = if crypto::is_encrypted_privkey(stored) {
        crypto::decrypt_private_key_hex_with(stored, &profile.evm_address, |kdf| match kdf {
            "pbkdf2" => {
                let pass = std::env::var("CAE_WALLET_PASSPHRASE")
                    .ok()
                    .filter(|v| !v.is_empty())
                    .map(Zeroizing::new)
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "Wallet private key is passphrase-encrypted; set CAE_WALLET_PASSPHRASE to decrypt it."
                        )
                    })?;
                Ok(crypto::KeyMaterial::Passphrase(pass))
            }
            "hkdf" => Ok(crypto::KeyMaterial::MasterKey(load_master_key(&path)?)),
            other => bail!("Unsupported encrypted private key KDF '{}'", other),
        })?
    } else {
        eprintln!(
            "{} Legacy unencrypted private key detected in {}. Re-initialize with `cae wallet init --local --force` after backing up to encrypt it at rest.",
            "WARNING:".yellow().bold(),
            path.display()
        );
        Zeroizing::new(stored.to_string())
    };
    if !crypto::address_from_private_key_hex(decrypted.as_str())?
        .eq_ignore_ascii_case(&profile.evm_address)
    {
        bail!("Stored private key does not match the wallet address; refusing to export.");
    }

    if !force {
        eprintln!(
            "{} Never share your private key. Anyone with this key can access your funds.",
            "WARNING:".red().bold()
        );
        if !confirm("Reveal private key?")? {
            bail!("Export cancelled. Run interactively and answer 'y', or pass --force.");
        }
    }

    let hex_key = Zeroizing::new(format!("0x{}", decrypted.trim_start_matches("0x")));
    if json_output {
        #[derive(serde::Serialize)]
        struct ExportKeyPayload<'a> {
            evm_address: &'a str,
            private_key: &'a str,
        }
        let payload = Zeroizing::new(serde_json::to_string_pretty(&ExportKeyPayload {
            evm_address: &profile.evm_address,
            private_key: hex_key.as_str(),
        })?);
        println!("{}", payload.as_str());
    } else {
        println!("{}", hex_key.as_str());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_loopback_url, sanitize_url};

    #[test]
    fn detects_ipv4_ipv6_and_localhost_loopback_urls() {
        assert!(is_loopback_url("http://[::1]:8545"));
        assert!(is_loopback_url("http://[::1]/rpc"));
        assert!(is_loopback_url("https://[::1]:8443/v2"));
        assert!(is_loopback_url("http://[0:0:0:0:0:0:0:1]:8545/rpc"));
        assert!(is_loopback_url("http://localhost:8545/rpc"));
        assert!(is_loopback_url("http://LOCALHOST:8545"));
        assert!(is_loopback_url("http://localhost.:8545"));
        assert!(is_loopback_url("http://user:pass@localhost:8545"));
        assert!(is_loopback_url("http://user:pass@127.0.0.1:8545"));
        assert!(is_loopback_url("http://user:pass@[::1]:8545/rpc"));
        assert!(is_loopback_url("http://127.0.0.1:8545"));
        assert!(is_loopback_url("http://127.0.0.2:8545"));
        assert!(is_loopback_url("http://127.255.255.254:8545"));
    }

    #[test]
    fn rejects_non_loopback_and_malformed_urls() {
        assert!(!is_loopback_url("https://sepolia.base.org"));
        assert!(!is_loopback_url("http://localhost.evil.com"));
        assert!(!is_loopback_url("http://localhost.evil.com:8545"));
        assert!(!is_loopback_url("https://127.0.0.1.example.com"));
        assert!(!is_loopback_url("http://evil.com/localhost"));
        assert!(!is_loopback_url(
            "http://evil.com/?next=http://127.0.0.1:8545"
        ));
        assert!(!is_loopback_url("http://[::2]:8545"));
        assert!(!is_loopback_url("http://0.0.0.0:8545"));
        assert!(!is_loopback_url("http://192.168.1.1:8545"));
        assert!(!is_loopback_url("http://localhost..:8545"));
        assert!(!is_loopback_url(""));
        assert!(!is_loopback_url("not-a-url"));
        assert!(!is_loopback_url("://localhost:8545"));
        assert!(!is_loopback_url("http://[::1"));
        assert!(!is_loopback_url("http://"));
        assert!(!is_loopback_url("localhost:8545"));
        assert!(!is_loopback_url("data:text/plain,localhost"));
    }

    #[test]
    fn sanitize_url_strips_userinfo_path_query_and_fragment() {
        assert_eq!(
            sanitize_url("https://base-mainnet.g.alchemy.com/v2/SECRET_KEY"),
            "https://base-mainnet.g.alchemy.com"
        );
        assert_eq!(
            sanitize_url("https://user:secret@rpc.example.com:8443/v2/KEY?api_key=SECRET#frag"),
            "https://rpc.example.com:8443"
        );
        assert_eq!(
            sanitize_url("http://127.0.0.1:8545/?token=SECRET_TOKEN"),
            "http://127.0.0.1:8545"
        );
        assert_eq!(
            sanitize_url("http://user:pass@[::1]:8545/v2/KEY?q=1"),
            "http://[::1]:8545"
        );
        assert_eq!(
            sanitize_url("not a valid url with SECRET_KEY"),
            "<invalid-url>"
        );
        assert_eq!(sanitize_url("://user:pass@host/SECRET"), "<invalid-url>");
        assert_eq!(sanitize_url("data:text/plain,SECRET"), "data://<redacted>");
    }
}
