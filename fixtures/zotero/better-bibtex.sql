-- Better BibTeX's keys for the sample library (only the table QuodPaper reads).
CREATE TABLE citationkey (itemID INT NOT NULL, itemKey TEXT NOT NULL, libraryID INT NOT NULL, citationKey TEXT NOT NULL, pinned INT DEFAULT 0);
INSERT INTO citationkey VALUES (1, 'ITEM1', 1, 'lovelace1843notes', 0);
