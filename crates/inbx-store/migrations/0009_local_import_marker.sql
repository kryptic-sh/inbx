-- Move mail stored by `inbx import` to `LOCAL_UIDVALIDITY`, which sync never
-- removes, and to UIDs from `LOCAL_UID_BASE`, which no IMAP action can send.
-- Older releases wrote it with uidvalidity 0, which synced rows can also carry,
-- so match the whole shape an import writes. A doubtful row is marked, and so
-- kept.
CREATE TEMP TABLE local_import AS
SELECT id,
       message_id,
       folder || '/' || uid || '/0' AS old_key,
       folder || '/' || (4294967296 + id) || '/-1' AS new_key
FROM messages
WHERE uidvalidity = 0
  AND provider_id IS NULL
  AND maildir_path IS NOT NULL
  AND headers_only = 0;

UPDATE messages
SET uid = 4294967296 + id,
    uidvalidity = -1
WHERE id IN (SELECT id FROM local_import);

-- Threading names a message without a Message-ID after its folder, uid and
-- uidvalidity. Containers reference each other, so check the keys at commit.
PRAGMA defer_foreign_keys = ON;

UPDATE thread_containers
SET message_id = local_import.new_key
FROM local_import
WHERE local_import.message_id IS NULL
  AND thread_containers.message_id = local_import.old_key;

UPDATE thread_containers
SET parent_id = local_import.new_key
FROM local_import
WHERE local_import.message_id IS NULL
  AND thread_containers.parent_id = local_import.old_key;

UPDATE thread_containers
SET root_id = local_import.new_key
FROM local_import
WHERE local_import.message_id IS NULL
  AND thread_containers.root_id = local_import.old_key;

UPDATE messages
SET thread_id = local_import.new_key
FROM local_import
WHERE local_import.message_id IS NULL
  AND messages.thread_id = local_import.old_key;

DROP TABLE local_import;
