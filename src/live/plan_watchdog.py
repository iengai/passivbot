"""Exit the process when ordinary planning has accepted no plan for too long.

A live bot can keep refreshing its account and printing health while no
ordinary plan is ever accepted (enarjord/passivbot#2505): its orders then go
unmanaged with no error to escalate. With ``PASSIVBOT_PLAN_STALL_EXIT_S`` set
(seconds, at least 600), a daemon thread checks the age of the last accepted
plan, or of the bot start before the first one (then against three times
the limit), and ends the process with ``PLAN_STALL_EXIT_CODE`` once it passes
the limit, so the supervisor can relaunch the bot. A thread, not a task, so a blocked event loop is caught too.
Unset, empty, zero or unparsable leaves the watchdog off.
"""

from __future__ import annotations

import logging
import os
import threading
import time

PLAN_STALL_EXIT_ENV = "PASSIVBOT_PLAN_STALL_EXIT_S"
PLAN_STALL_EXIT_CODE = 31
_MIN_LIMIT_S = 600
_CHECK_INTERVAL_S = 30.0


def stall_limit_ms(raw: str | None = None) -> int | None:
    if raw is None:
        raw = os.environ.get(PLAN_STALL_EXIT_ENV, "")
    try:
        seconds = int(str(raw).strip())
    except ValueError:
        return None
    if seconds <= 0:
        return None
    return max(_MIN_LIMIT_S, seconds) * 1000


def stalled_for_ms(bot, now_ms: int) -> int | None:
    """Time since the last accepted ordinary plan, or since the bot started."""
    reference = getattr(bot, "_console_ordinary_accepted_ms", None)
    if reference is None:
        reference = getattr(bot, "_health_start_ms", None)
    if reference is None:
        return None
    return max(0, int(now_ms) - int(reference))


def limit_for(bot, limit_ms: int) -> int:
    """A bot that has accepted no plan yet gets three times the limit.

    A fresh process facing an exchange outage cannot plan either; the longer
    first wait keeps such a relaunch cycle slow while the outage lasts.
    """
    if getattr(bot, "_console_ordinary_accepted_ms", None) is None:
        return 3 * limit_ms
    return limit_ms


def _exit_stalled(stalled_ms: int, limit_ms: int) -> None:
    logging.error(
        "[health] ordinary planning stalled past the watchdog limit | "
        "no_accepted_plan=%.1fs limit=%.0fs | exiting with code %d",
        stalled_ms / 1000.0,
        limit_ms / 1000.0,
        PLAN_STALL_EXIT_CODE,
    )
    for handler in logging.getLogger().handlers:
        try:
            handler.flush()
        except Exception:
            pass
    # os._exit: a stalled bot's own shutdown path may be what is stuck.
    os._exit(PLAN_STALL_EXIT_CODE)


_watched = {"bot": None, "thread": None}


def _run(limit_ms: int, clock, exit_fn, sleep, interval_s: float) -> None:
    while True:
        sleep(interval_s)
        bot = _watched["bot"]
        if bot is None:
            continue
        bot_limit_ms = limit_for(bot, limit_ms)
        stalled_ms = stalled_for_ms(bot, int(clock() * 1000))
        if stalled_ms is not None and stalled_ms >= bot_limit_ms:
            exit_fn(stalled_ms, bot_limit_ms)
            return


def start(bot, *, clock=time.time, exit_fn=_exit_stalled, sleep=time.sleep,
          interval_s: float = _CHECK_INTERVAL_S) -> threading.Thread | None:
    """Watch ``bot``: one thread per process, following the newest bot.

    passivbot's main loop builds a new bot for every in-process restart, so
    the thread reads whichever bot started last, never a discarded one.
    Returns the thread when this call started it, else None.
    """
    limit_ms = stall_limit_ms()
    if limit_ms is None:
        return None
    _watched["bot"] = bot
    if _watched["thread"] is not None:
        return None
    thread = threading.Thread(
        target=_run,
        args=(limit_ms, clock, exit_fn, sleep, interval_s),
        name="plan-stall-watchdog",
        daemon=True,
    )
    _watched["thread"] = thread
    thread.start()
    logging.info(
        "[config] plan stall watchdog on | limit=%.0fs exit_code=%d",
        limit_ms / 1000.0,
        PLAN_STALL_EXIT_CODE,
    )
    return thread
