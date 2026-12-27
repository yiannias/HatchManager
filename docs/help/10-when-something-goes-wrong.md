---
id: hatch.problems
title: When Something Goes Wrong
commands: []
keywords: [error, message, help, busy, not saved, cannot, refused, red line, missing, trouble]
related: [hatch.apply, hatch.how_it_repeats, hatch.manage, hatch.open]
---

Messages show at the bottom of the window. Find yours below. In these, NAME stands for your pattern's name.

## Drawing

- **"None of that is inside the tile"**: what you drew or moved missed the tile. Try again with at least part of it inside the dashed box.
- **"The tile cannot shrink past its geometry"**: something is in the way. Move or delete it first.
- **"That is not a number"**: type a size such as `3`, `1-1/2`, or `50mm`.
- **"Those three points do not make an arc"**: the points are in a line or too close together. Pick others.
- **"This line's angle cannot repeat in a hatch, and it cannot turn without breaking a joint."**: move one of the line's ends, or draw it again.

## Opening a Pattern

- **"NAME cannot be turned into a drawn tile because…"**: the pattern is too complex to edit here. It still works for hatching, and nothing was changed.
- **"NAME took too long to open. Click it again."**: click it again.

## In AutoCAD

### When You Apply

- **"Pattern names for AutoCAD start with a letter or a digit…"**: the name has a space or another character that AutoCAD does not take. Press F2, rename the pattern, and apply again.
- **"NAME is a built-in AutoCAD pattern."**: use another name.
- **"This drawing already has a pattern called NAME."**: hatches here use that name for a different pattern. Use another name.
- **"Your library already has a NAME, and another drawing may use it."**: to replace yours, click **Apply** again. The old one is kept as a backup. To keep both, rename this one first.
- **"Nothing was changed: one line's angle cannot repeat in a hatch."**: fix the marked line. See [How the Repeat Works](topic:hatch.how_it_repeats).
- **"This pattern has a line AutoCAD cannot read (over 80 characters)."** or **"…more than 6 dashes…"**: the tile is too detailed for AutoCAD. Try a smaller tile or fewer pieces.
- **"The pattern has no lines."**: draw something first.
- **"N on locked layers left alone"**: unlock those layers and apply again.
- **"The drawing's units changed since this pattern was opened."**: click **Apply** again. Changes you made are still open. If you had made none, the editor is empty: open the pattern first.

### When AutoCAD Does Not Answer

- **"AutoCAD is busy (a command or dialog is open)."**: finish the command or close the dialog, then try again.
- **"AutoCAD is still working on this, and may still finish."**: wait, then look at the drawing before you try again.
- **"AutoCAD is working on a different drawing than the Hatch Manager window."**: in AutoCAD, switch to the drawing that the message names.
- **"No drawing is open in AutoCAD."**: open a drawing.
- **"The Hatch Manager window could not start"**: follow what the rest of the message says. It asks you to try again or to reinstall.

### When You Rename or Delete

- **"NAME cannot be deleted, because hatches in this drawing use it."**: give those hatches another pattern first.
- **"You already have a pattern called NAME."**: pick another name.
- **"NAME was changed since this list was read, so it was not renamed."**: look at the pattern again, then rename it.

### When You Import

- **"No hatch patterns found in that file"**: the file has no patterns that can be read. Check that you picked the right one.
- **"Nothing was imported."**: every pattern was skipped or left out. Any reasons are in the message.

### When You Paste

- **"Nothing from AutoCAD is on the clipboard."**: copy some shapes in a drawing with Ctrl+C first.
- **"That is too much for one tile"**: copy fewer shapes.
- **"This pattern is only to look at."**: save it to My Patterns, and paste into the copy.

### Lost Changes

Switching drawings keeps your unsaved work open. If you replaced or deleted a saved pattern, look in the [backups folder](topic:hatch.manage).
