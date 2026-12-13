-- A small Zotero 7 database (only the tables and columns QuodPaper reads), for tests of the
-- read-only Zotero import (plan C2). The PDFs it names are made by the tests next to it:
-- storage/ATT1/lovelace.pdf, storage/ATT2/turing.pdf.
CREATE TABLE libraries (libraryID INTEGER PRIMARY KEY, type TEXT NOT NULL);
CREATE TABLE itemTypes (itemTypeID INTEGER PRIMARY KEY, typeName TEXT);
CREATE TABLE items (itemID INTEGER PRIMARY KEY, itemTypeID INT NOT NULL, libraryID INT NOT NULL, key TEXT NOT NULL);
CREATE TABLE fields (fieldID INTEGER PRIMARY KEY, fieldName TEXT);
CREATE TABLE itemDataValues (valueID INTEGER PRIMARY KEY, value UNIQUE);
CREATE TABLE itemData (itemID INT, fieldID INT, valueID INT, PRIMARY KEY (itemID, fieldID));
CREATE TABLE creators (creatorID INTEGER PRIMARY KEY, firstName TEXT, lastName TEXT, fieldMode INT);
CREATE TABLE creatorTypes (creatorTypeID INTEGER PRIMARY KEY, creatorType TEXT);
CREATE TABLE itemCreators (itemID INT, creatorID INT, creatorTypeID INT, orderIndex INT, PRIMARY KEY (itemID, creatorID, creatorTypeID, orderIndex));
CREATE TABLE tags (tagID INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE itemTags (itemID INT, tagID INT, type INT NOT NULL, PRIMARY KEY (itemID, tagID));
CREATE TABLE collections (collectionID INTEGER PRIMARY KEY, collectionName TEXT NOT NULL, parentCollectionID INT, libraryID INT NOT NULL, key TEXT NOT NULL);
CREATE TABLE collectionItems (collectionID INT, itemID INT, orderIndex INT DEFAULT 0, PRIMARY KEY (collectionID, itemID));
CREATE TABLE itemAttachments (itemID INTEGER PRIMARY KEY, parentItemID INT, linkMode INT, contentType TEXT, path TEXT);
CREATE TABLE deletedItems (itemID INTEGER PRIMARY KEY, dateDeleted DEFAULT CURRENT_TIMESTAMP NOT NULL);

INSERT INTO libraries VALUES (1, 'user'), (2, 'group');
INSERT INTO itemTypes VALUES (1, 'journalArticle'), (2, 'book'), (3, 'attachment'), (4, 'note');
INSERT INTO fields VALUES (1, 'title'), (2, 'date'), (3, 'publicationTitle'), (4, 'DOI'), (5, 'volume'), (6, 'pages');
INSERT INTO creatorTypes VALUES (1, 'author'), (2, 'editor');

-- 1: an article with a PDF, in "Computing" > "History"; 2: a book with a PDF, in "Computing";
-- 3: an article without a PDF; 4: a deleted article; 5: a note; 6: an item of a group library.
INSERT INTO items VALUES (1, 1, 1, 'ITEM1'), (2, 2, 1, 'ITEM2'), (3, 1, 1, 'ITEM3'), (4, 1, 1, 'GONE4'),
  (5, 4, 1, 'NOTE5'), (6, 1, 2, 'GROUP6'), (11, 3, 1, 'ATT1'), (12, 3, 1, 'ATT2');
INSERT INTO itemDataValues VALUES (1, 'Notes on the Analytical Engine'), (2, '1843-10-01'), (3, 'Scientific Memoirs'),
  (4, '10.1000/ADA.1843'), (5, '3'), (6, '666-731'), (7, 'On Computable Numbers'), (8, '1937'),
  (9, 'A paper without a file'), (10, '2001'), (11, 'Deleted'), (12, 'Group paper');
INSERT INTO itemData VALUES (1, 1, 1), (1, 2, 2), (1, 3, 3), (1, 4, 4), (1, 5, 5), (1, 6, 6),
  (2, 1, 7), (2, 2, 8), (3, 1, 9), (3, 2, 10), (4, 1, 11), (6, 1, 12);
INSERT INTO creators VALUES (1, 'Ada', 'Lovelace', 0), (2, 'Alan', 'Turing', 0), (3, 'Luigi', 'Menabrea', 0),
  (4, '', 'World Health Organization', 1);
INSERT INTO itemCreators VALUES (1, 1, 1, 0), (1, 3, 2, 1), (2, 2, 1, 0), (3, 4, 1, 0);
INSERT INTO tags VALUES (1, 'history'), (2, 'computing');
INSERT INTO itemTags VALUES (1, 1, 0), (1, 2, 0), (2, 2, 0);
INSERT INTO collections VALUES (1, 'Computing', NULL, 1, 'COLL1'), (2, 'History', 1, 1, 'COLL2'), (3, 'Group things', NULL, 2, 'COLL3');
INSERT INTO collectionItems VALUES (2, 1, 0), (1, 2, 0), (1, 3, 1), (3, 6, 0);
INSERT INTO itemAttachments VALUES (11, 1, 0, 'application/pdf', 'storage:lovelace.pdf'), (12, 2, 0, 'application/pdf', 'storage:turing.pdf');
INSERT INTO deletedItems (itemID) VALUES (4);
