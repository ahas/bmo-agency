import "@agency/test-support/setup";

import { describe, expect, test } from "bun:test";
import { join } from "node:path";

// The hook runs inside the gateway's LiteLLM, which the machine's own Python does not carry. The base
// class it extends is stood in for, so what is checked is the hook's own reading of a request body.
const driver = `
import asyncio, importlib.util, json, sys, types

custom_logger = types.ModuleType("litellm.integrations.custom_logger")
custom_logger.CustomLogger = type("CustomLogger", (), {})
for name in ("litellm", "litellm.integrations"):
    sys.modules[name] = types.ModuleType(name)
sys.modules["litellm.integrations.custom_logger"] = custom_logger

# The proxy's router, which holds one Anthropic-compatible entry: messages-model.
class Router:
    def get_model_list(self, model_name=None):
        if model_name == "messages-model":
            return [{"litellm_params": {"model": "anthropic/served"}}]
        if model_name == "deepseek-model":
            return [{"litellm_params": {"model": "deepseek/deepseek-flash", "api_base": "https://api.deepseek.com/v1"}}]
        return []
proxy_server = types.ModuleType("litellm.proxy.proxy_server")
proxy_server.llm_router = Router()
sys.modules["litellm.proxy"] = types.ModuleType("litellm.proxy")
sys.modules["litellm.proxy.proxy_server"] = proxy_server

spec = importlib.util.spec_from_file_location("thinking", sys.argv[1])
thinking = importlib.util.module_from_spec(spec)
spec.loader.exec_module(thinking)

cases = json.load(sys.stdin)
answers = [asyncio.run(thinking.handler.async_pre_call_hook(None, None, case["data"], case["call_type"])) for case in cases]
print(json.dumps(answers))
`;

type Body = Record<string, unknown>;

// Every case goes through one interpreter, since starting one is most of what a case costs.
async function hook(cases: { data: Body; call_type?: string }[]): Promise<Body[]> {
  const child = Bun.spawn(["python3", "-c", driver, join(import.meta.dir, "../../../crates/llm-gateway/hooks/thinking.py")], {
    stdin: new Blob([JSON.stringify(cases.map((c) => ({ call_type: "anthropic_messages", ...c })))]),
    stdout: "pipe",
    stderr: "pipe",
  });
  const [out, err, code] = await Promise.all([new Response(child.stdout).text(), new Response(child.stderr).text(), child.exited]);

  if (code !== 0) throw new Error(err);
  return JSON.parse(out);
}

const message = { model: "pair-0-1", max_tokens: 1024, messages: [{ role: "user", content: "hi" }] };
const sent = (headers: Record<string, string>, data: Body = message): Body => ({ ...data, proxy_server_request: { headers } });

describe("the gateway's thinking hook", () => {
  test("carries the caller's choice into the chat template and leaves the rest to the table", async () => {
    const [enabled, adaptive, disabled, absent, effortAlone, named, format, chat] = await hook([
      { data: { ...message, thinking: { type: "enabled", budget_tokens: 2048 } } },
      { data: { ...message, thinking: { type: "adaptive", display: "omitted" }, output_config: { effort: "medium" } } },
      { data: { ...message, thinking: { type: "disabled" } } },
      { data: { ...message } },
      { data: { ...message, output_config: { effort: "low" } } },
      { data: { ...message, thinking: { type: "enabled", budget_tokens: 2048 }, chat_template_kwargs: { enable_thinking: false, other: 1 } } },
      { data: { ...message, thinking: { type: "adaptive" }, output_config: { effort: "high", format: { type: "json_schema" } } } },
      { data: { model: "pair-0-1", messages: [], thinking: { type: "enabled" } }, call_type: "acompletion" },
    ]);

    expect(enabled).toEqual({ ...message, chat_template_kwargs: { enable_thinking: true } });
    expect(adaptive).toEqual({ ...message, chat_template_kwargs: { enable_thinking: true } });
    expect(disabled).toEqual({ ...message, chat_template_kwargs: { enable_thinking: false } });
    // Naming nothing keeps the table's off, and the effort alone never turns thinking on.
    expect(absent).toEqual(message);
    expect(effortAlone).toEqual(message);
    // A request that names the template's switch itself is asked as it named it.
    expect(named).toEqual({ ...message, chat_template_kwargs: { enable_thinking: false, other: 1 } });
    expect(format).toEqual({ ...message, output_config: { format: { type: "json_schema" } }, chat_template_kwargs: { enable_thinking: true } });
    // Only the Messages path is rewritten; a chat request is the gates' and is asked as it came.
    expect(chat).toEqual({ model: "pair-0-1", messages: [], thinking: { type: "enabled" } });
  });

  test("carries a run's thinking budget where the engine reads it, and only where the request thinks", async () => {
    const headers = { "x-bmo-thinking-budget": "32000" };
    const [carried, off, absent, noBudget, zero, upper] = await hook([
      { data: sent(headers, { ...message, thinking: { type: "adaptive" } }) },
      { data: sent(headers, { ...message, thinking: { type: "disabled" } }) },
      { data: sent(headers) },
      { data: { ...message, thinking: { type: "adaptive" } } },
      { data: sent({ "x-bmo-thinking-budget": "0" }, { ...message, thinking: { type: "adaptive" } }) },
      { data: sent({ "X-BMO-Thinking-Budget": "32000" }, { ...message, thinking: { type: "adaptive" } }) },
    ]);

    expect(carried).toEqual({
      ...message,
      proxy_server_request: { headers },
      chat_template_kwargs: { enable_thinking: true },
      reasoning_budget_tokens: 32000,
    });
    // Thinking off keeps no budget, and a request naming none keeps the table's off.
    expect(off).toEqual({ ...message, proxy_server_request: { headers }, chat_template_kwargs: { enable_thinking: false } });
    expect(absent).toEqual({ ...message, proxy_server_request: { headers } });
    expect(noBudget).toEqual({ ...message, chat_template_kwargs: { enable_thinking: true } });
    // A budget that is no positive whole number names none.
    expect(zero).toEqual({ ...message, proxy_server_request: { headers: { "x-bmo-thinking-budget": "0" } }, chat_template_kwargs: { enable_thinking: true } });
    expect(upper).toEqual({
      ...message,
      proxy_server_request: { headers: { "X-BMO-Thinking-Budget": "32000" } },
      chat_template_kwargs: { enable_thinking: true },
      reasoning_budget_tokens: 32000,
    });
  });

  test("leaves a DeepSeek address's thinking choice for LiteLLM and drops the effort that would turn it back on", async () => {
    const off = { ...message, model: "deepseek-model", thinking: { type: "disabled" }, output_config: { effort: "high" } };
    const on = { ...message, model: "deepseek-model", thinking: { type: "enabled" } };
    const bare = { ...message, model: "deepseek-model", output_config: { effort: "high", format: { type: "json_schema" } } };
    const [keptOff, keptOn, defaultOff] = await hook([{ data: off }, { data: on }, { data: bare }]);

    expect(keptOff).toEqual({ ...message, model: "deepseek-model", thinking: { type: "disabled" } });
    expect(keptOn).toEqual(on);
    expect(defaultOff).toEqual({
      ...message,
      model: "deepseek-model",
      thinking: { type: "disabled" },
      output_config: { format: { type: "json_schema" } },
    });
  });

  test("leaves an Anthropic-compatible address's thinking in the Messages request", async () => {
    const asked = { ...message, model: "messages-model", thinking: { type: "enabled", budget_tokens: 2048 }, output_config: { effort: "high" } };
    const [kept] = await hook([{ data: asked }]);

    expect(kept).toEqual(asked);
  });

  test("writes a named budget into an Anthropic-compatible address's thinking choice where it thinks", async () => {
    const headers = { "x-bmo-thinking-budget": "32000" };
    const [budgeted, off] = await hook([
      { data: sent(headers, { ...message, model: "messages-model", thinking: { type: "adaptive" } }) },
      { data: sent(headers, { ...message, model: "messages-model", thinking: { type: "disabled" } }) },
    ]);

    expect(budgeted).toEqual({
      ...message,
      model: "messages-model",
      proxy_server_request: { headers },
      thinking: { type: "enabled", budget_tokens: 32000 },
    });
    expect(off).toEqual({ ...message, model: "messages-model", proxy_server_request: { headers }, thinking: { type: "disabled" } });
  });
});
