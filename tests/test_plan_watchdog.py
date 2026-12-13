"""The plan stall watchdog exits only after the configured limit."""

from types import SimpleNamespace

import pytest

from live import plan_watchdog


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


def _drive(bot, times, limit_ms=600_000):
    clock_values = iter(times)
    exits = []

    def sleep(_):
        pass

    def clock():
        try:
            return next(clock_values)
        except StopIteration:
            raise SystemExit  # ends the loop when no exit fired

    try:
        plan_watchdog._run(
            bot, limit_ms, clock, lambda s, l: exits.append((s, l)), sleep, 0
        )
    except SystemExit:
        pass
    return exits


def test_run_exits_once_past_limit():
    bot = SimpleNamespace(_health_start_ms=0, _console_ordinary_accepted_ms=0)
    assert _drive(bot, [100.0, 599.0, 600.0]) == [(600_000, 600_000)]


def test_run_does_not_exit_while_plans_are_accepted():
    times = [minute * 60.0 for minute in range(1, 40)]

    class Bot:
        # Every check sees an acceptance 5 s old.
        _health_start_ms = 0

        @property
        def _console_ordinary_accepted_ms(self):
            return int(times_seen[-1] * 1000) - 5_000

    times_seen = []
    clock_iter = iter(times)

    def clock():
        try:
            t = next(clock_iter)
        except StopIteration:
            raise SystemExit
        times_seen.append(t)
        return t

    exits = []
    with pytest.raises(SystemExit):
        plan_watchdog._run(Bot(), 600_000, clock, lambda s, l: exits.append(s), lambda _: None, 0)
    assert exits == []


def test_start_is_off_without_env(monkeypatch):
    monkeypatch.delenv(plan_watchdog.PLAN_STALL_EXIT_ENV, raising=False)
    assert plan_watchdog.start(SimpleNamespace()) is None


def test_start_once_per_bot(monkeypatch):
    monkeypatch.setenv(plan_watchdog.PLAN_STALL_EXIT_ENV, "1800")
    bot = SimpleNamespace(_health_start_ms=0)
    blocker = []
    thread = plan_watchdog.start(
        bot, clock=lambda: 0.0, exit_fn=lambda s, l: blocker.append(s),
        sleep=lambda _: __import__("time").sleep(3600), interval_s=0,
    )
    assert thread is not None and thread.daemon
    assert plan_watchdog.start(bot) is None
