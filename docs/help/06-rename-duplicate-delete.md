---
id: hatch.manage
title: Renaming, Duplicating, and Deleting
commands: []
keywords: [rename, F2, duplicate, copy, delete, remove, right-click, backup, restore, get back]
related: [hatch.find_a_pattern, hatch.apply, hatch.import_export]
---

You can do all three with any pattern in **My Patterns**. Right-click its name for a menu, or use the buttons under the list.

## Renaming

1. Click the pattern, then press F2. You can also right-click it and choose **Rename**.
2. Type the new name and press Enter. Esc keeps the old name.

## Duplicating

1. Right-click the pattern and choose **Duplicate**, or click **Copy** under the list.
2. Type a name and press Enter.
3. Make your changes and click **Apply**. The copy is not saved until then.

## Deleting

1. Click the pattern, then click **Delete** under the list. You can also right-click it and choose **Delete**.
2. Click **Delete** again to confirm.

## In AutoCAD

- **Renaming changes no hatches.** Those already drawn look the same and keep the old name. Later changes to the renamed pattern do not reach them.
- **A pattern used in this drawing cannot be deleted.** Give those hatches another pattern first.
- Only the open drawing is checked. Hatches in other drawings keep their lines after you delete the pattern.
- Undo in AutoCAD does not bring back a deleted pattern or an old name.

### The Backups Folder

When you replace, rename, or delete a pattern, the old version is kept here:

`%APPDATA%\HatchManager\patterns\backups`

Paste that into the address bar of File Explorer to open it. Each file has the pattern's name, the date, and the time. The program never deletes them.

### Getting a Pattern Back

1. Click **Import from…** under the list.
2. Go to the backups folder and pick the file.
3. If you still have a pattern with that name, choose **Replace** or **Keep both**.
