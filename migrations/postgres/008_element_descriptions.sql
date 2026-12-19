-- elements.summary holds the long description and elements.image_url the photo (columns from 001).
ALTER TABLE elements ADD COLUMN summary_source TEXT;
ALTER TABLE elements ADD COLUMN summary_license TEXT;
ALTER TABLE elements ADD COLUMN image_credit TEXT;
ALTER TABLE elements ADD COLUMN image_page TEXT;
