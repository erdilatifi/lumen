ALTER TABLE traces ADD COLUMN status TEXT;
ALTER TABLE traces ADD COLUMN shown_answer TEXT;
UPDATE traces SET status = 'abstained' WHERE abstained = 1;
