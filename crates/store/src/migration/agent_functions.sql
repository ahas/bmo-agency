-- The settings a store holding agents is written; a row already held stands.
INSERT INTO "settings" ("key", "value")
SELECT held."key", held."value"
FROM (VALUES
  ('agent_function:screen-watcher', 'off'),
  ('narrator_road_given', ''),
  ('voyager_road_given', ''),
  ('seeker_road_given', ''),
  ('translator_road_given', ''),
  ('note-assistant_road_given', '')
) AS held("key", "value")
WHERE EXISTS (SELECT 1 FROM "role_agents")
ON CONFLICT ("key") DO NOTHING
