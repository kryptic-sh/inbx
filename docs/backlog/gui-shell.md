# When inbx gets a GUI

2026-05-04

inbx ships no GUI. It is to plug into a GUI shell shared across the kryptic-sh
apps rather than keep GUI glue of its own
([design](../design.md#html-and-a-gui); issue #4).

The issue waits on the `hjkl-editor-gui` adapter, tracked as hjkl#8. That was
closed as completed on 2026-05-19, superseded by hjkl's floem GUI binary and
adapter crates. `Rendered::html` (sanitised HTML) is already there for a shell.

The options, each leaving open whether such a GUI shows HTML mail in a webview
pane or as text:

- start now on hjkl's floem crates;
- wait until the shared shell exists;
- close #4 and ship no GUI.

Recommendation (not an answer): wait for the shared shell rather than build GUI
glue for inbx alone, and settle the webview pane with it.
