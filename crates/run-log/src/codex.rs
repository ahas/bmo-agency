//! What a Codex thread leaves in the run log (docs/run-records.md): the program standing in a pane leaves no
//! stream, so its send is read out of the thread's session record (its rollout), whose response items are the
//! messages, reasoning, calls and outputs.

use bmo_app_record::{Json, flatten, rollout_input, rollout_item};

use super::lines::{Line, called_tool, upstream_truncated};

fn text_field<'a>(value: &'a Json, name: &str) -> Option<&'a str> {
  value.get(name).and_then(Json::as_str)
}

/// The lines one line of a thread's rollout leaves: what the program said and thought, each tool it called, and
/// what each call handed back, tied to the call by its id. Neither the send's context nor the words put to it is
/// a line, and a call's output carries no mark of failure, so how it ended is left unverified.
pub fn rollout_lines(record: &Json) -> Vec<Line> {
  let Some(item) = rollout_item(record) else {
    return vec![];
  };
  let source_id = text_field(item, "id").map(str::to_owned);
  let call = text_field(item, "call_id").map(str::to_owned);

  match text_field(item, "type").unwrap_or_default() {
    "message" if text_field(item, "role") == Some("assistant") => item
      .get("content")
      .and_then(Json::as_array)
      .unwrap_or_default()
      .iter()
      .enumerate()
      .filter(|(_, block)| text_field(block, "type") == Some("output_text"))
      .filter_map(|(place, block)| {
        text_field(block, "text").filter(|text| !text.is_empty()).map(|text| Line {
          kind: "text",
          text: text.to_owned(),
          source_block: Some(place as i64),
          source_id: source_id.clone(),
          ..Line::default()
        })
      })
      .collect(),
    "reasoning" => {
      let said: Vec<&str> = item
        .get("summary")
        .and_then(Json::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|part| text_field(part, "text"))
        .filter(|text| !text.is_empty())
        .collect();

      if said.is_empty() {
        return vec![];
      }

      vec![Line {
        kind: "thinking",
        text: said.join("\n\n"),
        source_id,
        ..Line::default()
      }]
    }
    "function_call" | "custom_tool_call" => {
      let called = called_tool(text_field(item, "name").unwrap_or("tool"), &rollout_input(item));

      vec![Line {
        kind: "tool",
        name: Some(called.name.clone()),
        reference: call,
        source_id,
        state: Some("requested"),
        text: called.input.as_str().map_or_else(|| called.input.stringify(), str::to_owned),
        metadata: called
          .through_toolbook
          .then(|| Json::Object(vec![("throughToolbook".to_owned(), Json::Bool(true))])),
        ..Line::default()
      }]
    }
    "function_call_output" | "custom_tool_call_output" => vec![Line {
      kind: "tool-result",
      reference: call,
      source_id,
      state: Some("unverified"),
      upstream_truncated: upstream_truncated(&[Some(item)]),
      text: flatten(item.get("output")),
      ..Line::default()
    }],
    _ => vec![],
  }
}
