-- Whether the seat is used in places keeps every value it holds under the new name.

ALTER TABLE "role_agents" RENAME COLUMN "project_use" TO "place_use";
