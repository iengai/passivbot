fn valid_input_for_checks() -> OrchestratorInput {
    let mut input = activation_input(StrategyKind::TrailingMartingale, PositionSide::Long, false);
    let fix = |params: &mut BotParams| {
        params.hsl_panic_close_order_type = "market".into();
        params.unstuck_ema_span_0_minutes = 10.0;
        params.unstuck_ema_span_1_minutes = 20.0;
    };
    fix(&mut input.global.global_bot_params.long);
    fix(&mut input.global.global_bot_params.short);
    for symbol in &mut input.symbols {
        fix(&mut symbol.long.bot_params);
        fix(&mut symbol.short.bot_params);
    }
    input
}

#[test]
fn orchestrator_input_validate_accepts_a_valid_input() {
    let input = valid_input_for_checks();
    assert_eq!(crate::orchestrator_input::validate(&input), Ok(()));
}

#[test]
fn orchestrator_input_validate_rejects_what_the_wrapper_rejects() {
    let mut input = valid_input_for_checks();
    input.balance = 0.0;
    assert!(crate::orchestrator_input::validate(&input)
        .unwrap_err()
        .contains("balance"));

    let mut input = valid_input_for_checks();
    input
        .global
        .global_bot_params
        .short
        .hsl_panic_close_order_type = "stop".into();
    assert!(crate::orchestrator_input::validate(&input)
        .unwrap_err()
        .contains("hsl_panic_close_order_type"));

    let mut input = valid_input_for_checks();
    input.symbols[0].long.bot_params.unstuck_ema_span_0_minutes = 0.0;
    assert!(crate::orchestrator_input::validate(&input)
        .unwrap_err()
        .contains("unstuck_ema_span_0_minutes"));

    let mut input = valid_input_for_checks();
    input.global.loss_gate_enabled = true;
    input.global.loss_gate_max_drawdown_fraction = Some(f64::NAN);
    assert!(crate::orchestrator_input::validate(&input).is_err());
}
