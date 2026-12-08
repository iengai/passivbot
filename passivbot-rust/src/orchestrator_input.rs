//! Input checks that `compute_ideal_orders_json` runs before
//! `compute_ideal_orders`. They only reject inputs; pure Rust so that rlib
//! callers run the same checks as the Python wrapper.

use crate::orchestrator::OrchestratorInput;
use crate::types::{BotParams, BotParamsPair};

/// Every check `compute_ideal_orders_json` applies, in its order.
pub fn validate(input: &OrchestratorInput) -> Result<(), String> {
    validate_orchestrator_account_risk_inputs(input)?;
    validate_forager_score_weights_pair(&input.global.global_bot_params)?;
    for symbol in &input.symbols {
        for side in [&symbol.long, &symbol.short] {
            crate::entry_cooldown::validate(&side.bot_params)?;
            crate::rms_directionality::warmup_returns(
                side.bot_params.rms_directionality_ema_span_minutes,
            )?;
        }
    }
    validate_hsl_panic_close_order_type_pair(&input.global.global_bot_params)?;
    validate_hsl_risk_unstuck_orchestrator_input(input)?;
    Ok(())
}

fn validate_forager_score_weights_pair(bot_params: &BotParamsPair) -> Result<(), String> {
    for (pside, params) in [("long", &bot_params.long), ("short", &bot_params.short)] {
        if let Err(err) = params.forager_score_weights.canonicalize() {
            return Err(format!("bot.{pside}.{err}"));
        }
    }
    Ok(())
}

fn validate_hsl_panic_close_order_type_pair(bot_params: &BotParamsPair) -> Result<(), String> {
    for (pside, params) in [("long", &bot_params.long), ("short", &bot_params.short)] {
        match params.hsl_panic_close_order_type.as_str() {
            "market" | "limit" => {}
            raw => {
                return Err(format!(
                    "bot.{pside}.hsl_panic_close_order_type must be one of: market, limit; got {:?}",
                    raw
                ));
            }
        }
    }
    Ok(())
}

fn validate_finite_range(
    path: &str,
    value: f64,
    min_value: f64,
    max_value: Option<f64>,
    min_inclusive: bool,
) -> Result<(), String> {
    if !value.is_finite() {
        return Err(format!("{path} must be finite"));
    }
    let min_ok = if min_inclusive {
        value >= min_value
    } else {
        value > min_value
    };
    if !min_ok {
        let op = if min_inclusive { ">=" } else { ">" };
        return Err(format!("{path} must be finite and {op} {min_value}"));
    }
    if let Some(max_value) = max_value {
        if value > max_value {
            return Err(format!("{path} must be finite and <= {max_value}"));
        }
    }
    Ok(())
}

fn validate_hsl_risk_unstuck_bot_params(
    path_prefix: &str,
    pside: &str,
    params: &BotParams,
) -> Result<(), String> {
    match params.hsl_panic_close_order_type.as_str() {
        "market" | "limit" => {}
        raw => {
            return Err(format!(
                "{path_prefix}.hsl_panic_close_order_type must be one of: market, limit; got {:?}",
                raw
            ));
        }
    }
    validate_finite_range(
        &format!("{path_prefix}.risk_entry_cooldown_minutes"),
        params.risk_entry_cooldown_minutes,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.total_wallet_exposure_limit_ratio"),
        params.total_wallet_exposure_limit_ratio,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.wallet_exposure_limit_ratio"),
        params.wallet_exposure_limit_ratio,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.risk_wel_enforcer_threshold_ratio"),
        params.risk_wel_enforcer_threshold_ratio,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.risk_twel_enforcer_threshold_ratio"),
        params.risk_twel_enforcer_threshold_ratio,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.risk_we_excess_allowance_fraction"),
        params.risk_we_excess_allowance_fraction,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.unstuck_loss_allowance_fraction"),
        params.unstuck_loss_allowance_fraction,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        &format!("{path_prefix}.unstuck_exposure_trigger_ratio"),
        params.unstuck_exposure_trigger_ratio,
        0.0,
        None,
        true,
    )?;
    for (key, span) in [
        (
            "unstuck_ema_span_0_minutes",
            params.unstuck_ema_span_0_minutes,
        ),
        (
            "unstuck_ema_span_1_minutes",
            params.unstuck_ema_span_1_minutes,
        ),
    ] {
        if !span.is_finite() || span <= 0.0 {
            return Err(format!("{path_prefix}.{key} must be positive and finite"));
        }
    }
    if !params.unstuck_ema_distance_fraction.is_finite() {
        return Err(format!(
            "{path_prefix}.unstuck_ema_distance_fraction must be finite"
        ));
    }
    if pside == "long" && params.unstuck_ema_distance_fraction <= -1.0 {
        return Err(format!(
            "{path_prefix}.unstuck_ema_distance_fraction must be > -1.0"
        ));
    }
    if pside == "short" && params.unstuck_ema_distance_fraction >= 1.0 {
        return Err(format!(
            "{path_prefix}.unstuck_ema_distance_fraction must be < 1.0"
        ));
    }
    Ok(())
}

fn validate_hsl_risk_unstuck_orchestrator_input(input: &OrchestratorInput) -> Result<(), String> {
    validate_hsl_risk_unstuck_bot_params("bot.long", "long", &input.global.global_bot_params.long)?;
    validate_hsl_risk_unstuck_bot_params(
        "bot.short",
        "short",
        &input.global.global_bot_params.short,
    )?;
    for symbol in &input.symbols {
        validate_hsl_risk_unstuck_bot_params(
            &format!("symbols[{}].long.bot_params", symbol.symbol_idx),
            "long",
            &symbol.long.bot_params,
        )?;
        validate_hsl_risk_unstuck_bot_params(
            &format!("symbols[{}].short.bot_params", symbol.symbol_idx),
            "short",
            &symbol.short.bot_params,
        )?;
    }
    Ok(())
}

fn validate_orchestrator_account_risk_inputs(input: &OrchestratorInput) -> Result<(), String> {
    validate_finite_range("balance", input.balance, 0.0, None, false)?;
    let balance_raw = if input.balance_raw.is_finite() {
        input.balance_raw
    } else {
        input.balance
    };
    validate_finite_range("balance_raw", balance_raw, 0.0, None, false)?;
    crate::close_risk::active_gate_cap(
        input.global.loss_gate_enabled,
        input.global.loss_gate_max_drawdown_fraction,
    )?;
    validate_finite_range(
        "global.unstuck_allowance_long",
        input.global.unstuck_allowance_long,
        0.0,
        None,
        true,
    )?;
    validate_finite_range(
        "global.unstuck_allowance_short",
        input.global.unstuck_allowance_short,
        0.0,
        None,
        true,
    )?;
    Ok(())
}
