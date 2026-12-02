-- The place a slot request takes its seats from (docs/role-agents.md, 「The place a seat belongs to」;
-- docs/role-slots.md, 「Who takes a slot」). A request of no place is for the global place, which is where every
-- run that is no item's launch stands; a run of a project's queue names that project, and is let in on no seat
-- of another place.

ALTER TABLE "role_slot_requests" ADD COLUMN "seat_place" text;
