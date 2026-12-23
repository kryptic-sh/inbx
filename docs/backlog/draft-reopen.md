# A saved draft can't be reopened

2026-08-02

No inbx code loads a message from Drafts back into `Composer`: it can be read,
not finished. For an encrypted draft no client without the key can finish it
either.

Drafts also go one way only. The composer and `inbx draft save` append to the
server's Drafts folder; nothing keeps a local copy of a draft being written, or
brings a later edit of it back.
