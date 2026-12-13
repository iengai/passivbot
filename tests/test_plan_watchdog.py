"""The plan stall watchdog exits only after the configured limit."""

import time
from types import SimpleNamespace

import pytest

from live import plan_watchdog


@pytest.fixture(autouse=True)
def _fresh_watch(monkeypatch):
    monkeypatch.setitem(plan_watchdog._watched, "bot", None)
    monkeypatch.setitem(plan_watchdog._watched, "thread", None)


@pytest.mark.parametrize(
    ("raw", "expected"),
    [
        ("", None),
        ("0", None),
        ("-5", None),
        ("thirty", None),
        ("60", 600_000),
        ("1800", 1_800_000),
        (" 900 ", 900_000),
    ],
)
def test_stall_limit_ms(raw, expected):
    assert plan_watchdog.stall_limit_ms(raw) == expected


def test_stalled_for_uses_last_acceptance_then_start():
    bot = SimpleNamespace(_health_start_ms=1_000)
    assert plan_watchdog.stalled_for_ms(bot, 61_000) == 60_000
    bot._console_ordinary_accepted_ms = 50_000
    assert plan_watchdog.stalled_for_ms(bot, 61_000) == 11_000
    assert plan_watchdog.stalled_for_ms(SimpleNamespace(), 61_000) is None


def test_limit_is_tripled_before_the_first_plan():
    assert plan_watchdog.limit_for(SimpleNamespace(), 600_000) == 1_800_000
    accepted = SimpleNamespace(_console_ordinary_accepted_ms=0)
    assert plan_watchdog.limit_for(accepted, 600_000) == 600_000


def _drive(times, limit_ms=600_000, on_tick=None):
    """Run the loop over the given clock readings; returns the exits it made."""
    clock_values = iter(times)
    exits = []

    def clock():
        try:
            now = next(clock_values)
        except StopIteration:
            raise SystemExit  # ends the loop when no exit fired
        if on_tick is not None:
            on_tick(now)
        return now

    try:
        plan_watchdog._run(limit_ms, clock, lambda s, l: exits.append((s, l)), lambda _: None, 0)
    except SystemExit:
        pass
    return exits


def test_run_exits_once_past_limit():
    plan_watchdog._watched["bot"] = SimpleNamespace(
        _health_start_ms=0, _console_ordinary_accepted_ms=0
    )
    assert _drive([100.0, 599.0, 600.0]) == [(600_000, 600_000)]


def test_run_waits_three_limits_before_the_first_plan():
    plan_watchdog._watched["bot"] = SimpleNamespace(_health_start_ms=0)
    assert _drive([600.0, 1_799.0]) == []
    assert _drive([1_800.0]) == [(1_800_000, 1_800_000)]


def test_run_does_not_exit_while_plans_are_accepted():
    bot = SimpleNamespace(_health_start_ms=0, _console_ordinary_accepted_ms=0)
    plan_watchdog._watched["bot"] = bot

    def accept(now):
        bot._console_ordinary_accepted_ms = int(now * 1000) - 5_000

    assert _drive([minute * 60.0 for minute in range(1, 40)], on_tick=accept) == []


def test_run_follows_the_newest_bot():
    stale = SimpleNamespace(_health_start_ms=0, _console_ordinary_accepted_ms=0)
    fresh = SimpleNamespace(_health_start_ms=0, _console_ordinary_accepted_ms=0)
    plan_watchdog._watched["bot"] = stale

    def restart_then_accept(now):
        plan_watchdog._watched["bot"] = fresh
        fresh._console_ordinary_accepted_ms = int(now * 1000) - 5_000

    assert _drive([minute * 60.0 for minute in range(1, 40)], on_tick=restart_then_accept) == []


def test_start_is_off_without_env(monkeypatch):
    monkeypatch.delenv(plan_watchdog.PLAN_STALL_EXIT_ENV, raising=False)
    assert plan_watchdog.start(SimpleNamespace()) is None
    assert plan_watchdog._watched["bot"] is None


def test_start_runs_one_thread_and_rebinds_the_bot(monkeypatch):
    monkeypatch.setenv(plan_watchdog.PLAN_STALL_EXIT_ENV, "1800")
    first, second = SimpleNamespace(_health_start_ms=0), SimpleNamespace(_health_start_ms=0)
    thread = plan_watchdog.start(
        first, clock=lambda: 0.0, exit_fn=lambda s, l: None,
        sleep=lambda _: time.sleep(3600), interval_s=0,
    )
    assert thread is not None and thread.daemon
    assert plan_watchdog.start(second) is None
    assert plan_watchdog._watched["bot"] is second
