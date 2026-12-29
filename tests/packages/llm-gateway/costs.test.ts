import "@agency/test-support/setup";

import { describe, expect, test } from "bun:test";
import { join } from "node:path";

// LiteLLM is stood in for, in the layout of a release that keeps the stream reader on its own and in the one
// before it, so what is checked is that the hook finds the reader in either.
const driver = `
import importlib.util, json, sys, types

def module(name, **members):
    made = types.ModuleType(name)
    made.__dict__.update(members)
    sys.modules[name] = made

def read(line):
    return json.loads(line[5:]) if line.startswith("data:") else None

class Stream:
    @staticmethod
    def _convert_raw_bytes_to_str_lines(chunks):
        return b"".join(chunks).decode().splitlines()

for name in ("httpx", "litellm", "litellm.integrations", "litellm.llms", "litellm.llms.anthropic",
             "litellm.llms.anthropic.chat", "litellm.llms.anthropic.messages", "litellm.proxy",
             "litellm.proxy.pass_through_endpoints", "litellm.proxy.pass_through_endpoints.llm_provider_handlers"):
    module(name)
module("litellm.integrations.custom_logger", CustomLogger=type("CustomLogger", (), {}))
module("litellm.llms.anthropic.chat.transformation", AnthropicConfig=type("AnthropicConfig", (), {}))
module("litellm.proxy.pass_through_endpoints.streaming_handler", PassThroughStreamingHandler=Stream)

if sys.argv[2] == "new":
    module("litellm.llms.anthropic.messages.stream_assembly", extract_sse_data=read)
else:
    handler = type("Handler", (), {"_extract_sse_data": staticmethod(read)})
    module("litellm.proxy.pass_through_endpoints.llm_provider_handlers.anthropic_passthrough_logging_handler",
           AnthropicPassthroughLoggingHandler=handler)

spec = importlib.util.spec_from_file_location("costs", sys.argv[1])
costs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(costs)
print(json.dumps(costs.streamed_iterations([sys.stdin.buffer.read()])))
`;

const hook = join(import.meta.dir, "../../../crates/llm-gateway/hooks/costs.py");
const event = (body: unknown) => `data: ${JSON.stringify(body)}\n\n`;
const delta = (iterations: unknown[]) => event({ type: "message_delta", usage: { iterations } });

async function read(layout: "new" | "old", stream: string): Promise<unknown> {
  const child = Bun.spawn(["python3", "-c", driver, hook, layout], {
    stdin: new Blob([stream]),
    stdout: "pipe",
    stderr: "pipe",
  });
  const [out, err, code] = await Promise.all([new Response(child.stdout).text(), new Response(child.stderr).text(), child.exited]);

  if (code !== 0) throw new Error(err);
  return JSON.parse(out);
}

describe("the gateway's cost hook", () => {
  test.each(["new", "old"] as const)("reads the last usage's iterations of a stream on the %s LiteLLM layout", async (layout) => {
    const last = [{ type: "message" }, { type: "advisor_message", model: "advisor" }];
    const stream = delta([{ type: "message" }]) + delta(last) + event({ type: "message_stop" });

    expect(await read(layout, stream)).toEqual(last);
  });
});
