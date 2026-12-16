"""Carries a Messages request's thinking to a backend that reads it from its chat template.

The caller decides whether the model thinks, and on Anthropic's Messages API it says so in
`thinking`. The backends behind this gateway are OpenAI-compatible chat servers that read the
choice as `enable_thinking` in `chat_template_kwargs`, and the gateway's own translation of
`thinking` neither reaches that nor stays on the chat path: it becomes OpenAI's reasoning effort,
which the template does not read, and sends the request to the Responses API, which the backends
do not serve. So the choice is written where the template reads it and the Anthropic form of it is
taken out before the request is routed, and the request goes to chat completions like any other
(docs/own-llm.md, 「The gateway」).

A run whose road names a thinking budget says it in `x-bmo-thinking-budget`, on every request of
the run. The template has no word for how many tokens thinking may spend, so the budget is written
where the engine reads it: `reasoning_budget_tokens` in the chat request. An Anthropic-compatible
address reads the Messages request itself, so there the budget is written into its `thinking`
choice, `enabled` with `budget_tokens`, where the request thinks. A request naming no budget gets
neither field, as before, and a run that thinks not keeps no budget.

The answer needs nothing from here: the gateway already turns the `reasoning_content` a backend
answers with into the Messages answer's thinking block, streamed or not.
"""

from litellm.integrations.custom_logger import CustomLogger

# The `thinking` types that ask the model to think, and the one that asks it not to. Any other
# value names nothing, and the table's default stands.
THINKING_ON = frozenset({"enabled", "adaptive"})
THINKING_OFF = "disabled"

# The header a run names its thinking budget in, as the program's custom headers send it.
THINKING_BUDGET_HEADER = "x-bmo-thinking-budget"
# The body field an OpenAI-compatible engine reads its thinking budget from.
BUDGET_FIELD = "reasoning_budget_tokens"


def header_value(data: dict, name: str):
    """The request's header of that name, whatever its case, or None."""
    request = data.get("proxy_server_request")
    headers = request.get("headers") if isinstance(request, dict) else None
    if not isinstance(headers, dict):
        return None
    for key, value in headers.items():
        if isinstance(key, str) and key.lower() == name:
            return value
    return None


def named_budget(data: dict):
    """The positive whole number of tokens the request's header names, or None."""
    value = header_value(data, THINKING_BUDGET_HEADER)
    if not isinstance(value, str):
        return None
    value = value.strip()
    if not value.isdigit():
        return None
    budget = int(value)
    return budget if budget > 0 else None


def asks_messages(model) -> bool:
    """Whether every entry the table holds for the model is an Anthropic-compatible address (docs/providers.md,
    「The form」): such a backend reads a Messages request's own thinking and has no chat template, so nothing is
    moved into one for it."""
    try:
        from litellm.proxy.proxy_server import llm_router
    except ImportError:
        return False
    if llm_router is None or not isinstance(model, str):
        return False
    entries = [entry for entry in llm_router.get_model_list(model_name=model) or [] if isinstance(entry, dict)]
    return bool(entries) and all(
        str((entry.get("litellm_params") or {}).get("model", "")).startswith("anthropic/") for entry in entries
    )


def served_by_deepseek(model) -> bool:
    """Whether the table serves the model at DeepSeek's own OpenAI-compatible address, which reads a disabled
    thinking choice from the Messages request's `thinking` field itself as `reasoning_effort` and ignores
    `chat_template_kwargs`, so the hook leaves that field in the request."""
    try:
        from litellm.proxy.proxy_server import llm_router
    except ImportError:
        return False
    if llm_router is None or not isinstance(model, str):
        return False
    entries = [entry for entry in llm_router.get_model_list(model_name=model) or [] if isinstance(entry, dict)]
    for entry in entries:
        params = entry.get("litellm_params") or {}
        if str(params.get("model", "")).startswith("deepseek/") or "api.deepseek.com" in str(params.get("api_base", "")):
            return True
    return False


def carry_deepseek(data: dict) -> dict:
    """The Messages request for a DeepSeek address, with parts LiteLLM would read over the thinking choice
    taken out: `output_config.effort` becomes a reasoning effort that turns thinking back on, so it is dropped,
    and a request naming no thinking choice gets the table's default off."""
    output_config = data.get("output_config")
    if isinstance(output_config, dict) and "effort" in output_config:
        rest = {key: value for key, value in output_config.items() if key != "effort"}
        if rest:
            data["output_config"] = rest
        else:
            del data["output_config"]
    thinking = data.get("thinking")
    if not isinstance(thinking, dict) or "type" not in thinking:
        data["thinking"] = {"type": "disabled"}
    return data


def carry_thinking(data: dict) -> dict:
    """The Messages request body with its thinking choice moved into `chat_template_kwargs`, and its budget
    into the field the engine reads, where the request thinks.

    A request that names `enable_thinking` itself is asked as it named it; the Anthropic fields are
    taken out all the same, so that nothing sends it to the Responses API.
    """
    thinking = data.pop("thinking", None)
    output_config = data.get("output_config")

    # The effort is Anthropic's depth of thinking, which a chat template has no word for. Left in, it
    # becomes a reasoning effort the backend does not read; on its own it never turns thinking on.
    if isinstance(output_config, dict) and "effort" in output_config:
        rest = {key: value for key, value in output_config.items() if key != "effort"}
        if rest:
            data["output_config"] = rest
        else:
            del data["output_config"]

    kind = thinking.get("type") if isinstance(thinking, dict) else None
    template = data.get("chat_template_kwargs")
    template = dict(template) if isinstance(template, dict) else {}

    if kind in THINKING_ON:
        enable = True
    elif kind == THINKING_OFF:
        enable = False
    else:
        enable = None

    if enable is not None:
        template.setdefault("enable_thinking", enable)
        data["chat_template_kwargs"] = template

    budget = named_budget(data)
    if budget is not None and template.get("enable_thinking") is True:
        data[BUDGET_FIELD] = budget
    return data


def carry_budget_in_messages(data: dict) -> dict:
    """The Messages request of an Anthropic-compatible address with a named budget in its thinking choice,
    where the request thinks."""
    budget = named_budget(data)
    thinking = data.get("thinking")
    if budget is None or not isinstance(thinking, dict) or thinking.get("type") not in THINKING_ON:
        return data
    data["thinking"] = {"type": "enabled", "budget_tokens": budget}
    return data


class ThinkingCarrier(CustomLogger):
    async def async_pre_call_hook(self, user_api_key_dict, cache, data, call_type):
        if call_type != "anthropic_messages":
            return data
        if served_by_deepseek(data.get("model")):
            return carry_deepseek(data)
        if asks_messages(data.get("model")):
            return carry_budget_in_messages(data)
        return carry_thinking(data)


handler = ThinkingCarrier()
