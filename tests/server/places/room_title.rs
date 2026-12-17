//! A room's title, as the consumer that owns the room answers it.

use agency_server::hooks::Hooks;
use agency_server::places::RoomTitle;

#[tokio::test]
async fn a_room_names_no_title_until_its_owner_answers_one() {
  let hooks = Hooks::default();

  assert_eq!(hooks.ask::<RoomTitle>(7).await, None);

  hooks.register::<RoomTitle, _, _>(|chat_id| async move { Some(format!("room {chat_id}")) });

  assert_eq!(hooks.ask::<RoomTitle>(7).await.as_deref(), Some("room 7"));
}
