;;; org-golden-list.el --- make the .after.org + .after.point (or .error) golden for one list case  -*- lexical-binding: t -*-
(require 'org)
(require 'org-list)
(require 'cl-lib)

(defun ogl--cmd (file)
  "Return (LINE COL OP) from `line=L col=C op=OP'. COL counts characters, from 0."
  (with-temp-buffer
    (insert-file-contents file)
    (let ((s (string-trim-right (buffer-string))))
      (unless (string-match "\\`line=\\([0-9]+\\) col=\\([0-9]+\\) op=\\(\\S-+\\)\\'" s)
        (error "bad cmd %s" s))
      (list (string-to-number (match-string 1 s)) (string-to-number (match-string 2 s))
            (match-string 3 s)))))

(defun ogl--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert text)
      (write-region (point-min) (point-max) path nil 'silent))))

(defun ogl--byte-point (before)
  "Point as a byte offset into the file's bytes: BOM and CR counted, as the outline driver's callers do."
  (let* ((raw (with-temp-buffer
                (set-buffer-multibyte nil)
                (insert-file-contents-literally before)
                (buffer-string)))
         (bom (and (>= (length raw) 3) (equal (substring raw 0 3) "\357\273\277")))
         (crlf (string-match-p "\r\n" raw))
         (s (buffer-substring-no-properties (point-min) (point))))
    (+ (if bom 3 0)
       (length (encode-coding-string s 'utf-8-unix))
       (if crlf (cl-count ?\n s) 0))))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmd (ogl--cmd (concat base ".cmd")))
         (line (nth 0 cmd)) (col (nth 1 cmd)) (op (nth 2 cmd))
         (create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
         (org-startup-folded 'showeverything)
         (fixed (encode-time (list 0 0 10 21 11 2026 nil nil t)))
         (prompt nil))
    (cl-letf (((symbol-function 'y-or-n-p) (lambda (p) (setq prompt p) nil))
              ((symbol-function 'yes-or-no-p) (lambda (p) (setq prompt p) nil))
              ((symbol-function 'current-time) (lambda (&rest _) fixed)))
      (condition-case err
          (progn
            (find-file before)
            (goto-char (point-min))
            (forward-line (1- line))
            (forward-char col)
            (cond
             ((equal op "insert-item") (let ((org-M-RET-may-split-line nil)) (org-insert-item)))
             ((equal op "insert-item-checkbox") (let ((org-M-RET-may-split-line nil)) (org-insert-item t)))
             ((equal op "cycle-bullet") (org-cycle-list-bullet))
             ((equal op "indent") (org-indent-item))
             ((equal op "outdent") (org-outdent-item))
             ((equal op "indent-subtree") (org-indent-item-tree))
             ((equal op "outdent-subtree") (org-outdent-item-tree))
             ((equal op "move-up") (org-move-item-up))
             ((equal op "move-down") (org-move-item-down))
             ((equal op "ctrl-c-ctrl-c") (org-ctrl-c-ctrl-c))
             ((equal op "toggle-checkbox") (org-toggle-checkbox))
             ((equal op "toggle-checkbox-add") (org-toggle-checkbox (quote (4))))
             ((string-prefix-p "todo:" op)
              (org-todo (substring op 5))
              ;; post-command-hook never runs in batch: flush the log note by hand.
              (when org-log-setup (org-add-log-note)))
             (t (error "bad op %s" op)))
            (if prompt
                (ogl--write (concat base ".error") (format "prompt: %s\n" prompt))
              (let ((coding-system-for-write (or buffer-file-coding-system 'utf-8-unix)))
                (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent))
              (ogl--write (concat base ".after.point") (format "point=%d\n" (ogl--byte-point before)))))
        (error
         (ogl--write (concat base ".error") (format "%s\n" (error-message-string err))))))
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
