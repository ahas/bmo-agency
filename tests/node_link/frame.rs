//! A frame of the link reads back as it was written.

use node_link::frame::*;

#[test]
fn a_frame_reads_back_as_written() {
  let frame = Frame::Append {
    pull: 2,
    path: "a/b.jsonl".into(),
    offset: 9,
    data: encode(b"{\"x\":1}\n"),
    list: Some(3),
  };
  let back = Frame::read(&frame.line()).expect("reads");

  assert_eq!(back, frame);
}

#[test]
fn a_watch_from_an_end_that_numbers_no_list_reads_as_holding_nothing() {
  assert_eq!(
    Frame::read(r#"{"t":"watch","pulls":[]}"#),
    Some(Frame::Watch {
      pulls: vec![],
      held: vec![],
      list: None
    })
  );
}

#[test]
fn the_temporary_folders_request_and_answer_read_back_as_written() {
  let request = Frame::SweepTemps {
    asked: 7,
    rules: session_temps::Rules {
      keep_secs: 9,
      large_bytes: 10,
      keep: vec!["a".into()],
    },
  };
  let answer = Frame::SweptTemps {
    asked: 7,
    report: session_temps::Report {
      held: Some(session_temps::Held::KeepListEmpty),
      large: vec![session_temps::Large {
        path: "/t/s/000000000001".into(),
        bytes: 11,
        kept: Some(session_temps::Why::Held),
      }],
      ..Default::default()
    },
  };

  for frame in [request, answer] {
    assert_eq!(Frame::read(&frame.line()), Some(frame));
  }
}
