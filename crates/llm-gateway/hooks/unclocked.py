"""Takes the wait off every request but a rerank or an embedding ask whose caller named one.

A request on the gateway is not given up on a clock: it is waited for until its backend answers or its
connection is refused or broken (docs/own-llm.md, 「The gateway」). LiteLLM has no value that means no wait —
an entry naming none falls to the proxy-wide default, and an infinite one fails the connection — so no entry
names one, and after the entry a request goes to is chosen and before the request is sent, this hook hands
the request a wait with no limit. A rerank or an embedding ask that names its own wait in
`x-litellm-timeout`, in seconds, keeps it: the gateway does not pass on a caller that leaves, so that wait is
what lets go of the engine's request once its caller no longer waits.
"""

import math

import httpx

from litellm.integrations.custom_logger import CustomLogger

BOUNDABLE = ("embedding", "aembedding", "rerank", "arerank")
WAIT_HEADER = "x-litellm-timeout"


class NoRetry(int):
    """A zero that holds: LiteLLM reads `max_retries or 2` on the embedding route, which drops a plain zero."""

    def __bool__(self):
        return True


def named_wait(kwargs: dict):
    """The seconds the caller's header names; none where it names no wait that can be kept."""
    headers = (kwargs.get("proxy_server_request") or {}).get("headers") or {}
    for name, value in headers.items():
        if name.lower() == WAIT_HEADER:
            try:
                seconds = float(value)
            except ValueError:
                return None
            return seconds if math.isfinite(seconds) and seconds > 0 else None
    return None


def set_the_wait(kwargs: dict, call_type):
    """The request with the wait its caller named where it may name one, else with no limit."""
    seconds = named_wait(kwargs) if call_type in BOUNDABLE else None
    kwargs["timeout"] = httpx.Timeout(seconds)
    kwargs.pop("stream_timeout", None)
    if seconds is not None:
        # The provider's client would otherwise ask the engine again, each time for the whole wait.
        kwargs["max_retries"] = NoRetry(0)
    return kwargs


class Unclocked(CustomLogger):
    async def async_pre_call_deployment_hook(self, kwargs, call_type):
        return set_the_wait(kwargs, call_type)


handler = Unclocked()
