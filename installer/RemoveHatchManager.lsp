;;; RemoveHatchManager.lsp: takes out of AutoCAD what HatchManager added and would stay.
;;; Load it, type HATCHMANAGERREMOVE, then close AutoCAD and delete HatchManager.bundle.
;;; It changes the support path (its own entries only) and the menu bar. It deletes no file:
;;; the saved patterns stay in %APPDATA%\HatchManager\patterns.

(vl-load-com)

(defun hr:folder () (strcat (getenv "APPDATA") "\\HatchManager\\patterns"))

(defun hr:shipped () (strcat (getenv "ProgramW6432") "\\Autodesk\\ApplicationPlugins\\HatchManager.bundle\\Contents\\Library"))

(defun hr:split (text / at parts)
  (while (setq at (vl-string-search ";" text))
    (setq parts (cons (substr text 1 at) parts) text (substr text (+ at 2))))
  (reverse (cons text parts)))

(defun hr:same (a b)
  (= (strcase (vl-string-right-trim "\\" (vl-string-trim " " a)))
     (strcase (vl-string-right-trim "\\" (vl-string-trim " " b)))))

(defun hr:join (parts)
  (apply 'strcat (cons (car parts) (mapcar '(lambda (part) (strcat ";" part)) (cdr parts)))))

(defun c:HATCHMANAGERREMOVE (/ files entries kept found)
  (setq files (vla-get-files (vla-get-preferences (vlax-get-acad-object)))
        entries (hr:split (vla-get-supportpath files))
        kept (vl-remove-if '(lambda (entry) (or (hr:same entry (hr:folder)) (hr:same entry (hr:shipped)))) entries))
  (cond
    ((= (length kept) (length entries)) (princ "\nThe support path had no HatchManager folder."))
    ((null kept) (princ "\nThe support path was left alone: nothing else is in it."))
    (T (vla-put-supportpath files (hr:join kept))
       (princ "\nTook the HatchManager folder off the support path.")))
  (vlax-for menu (vla-get-menubar (vlax-get-acad-object))
    (if (= "HatchManager" (vla-get-name menu)) (setq found menu)))
  (cond
    ((null found) (princ "\nThe menu bar had no HatchManager menu."))
    ((vl-catch-all-error-p (vl-catch-all-apply 'vla-removefrommenubar (list found)))
     (princ "\nThe HatchManager menu could not be removed."))
    (T (princ "\nTook the HatchManager menu off the menu bar.")))
  (princ "\nNow close AutoCAD, and delete the HatchManager.bundle folder.")
  (princ))

(princ "\nType HATCHMANAGERREMOVE to take HatchManager out.")
(princ)
