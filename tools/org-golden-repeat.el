;;; org-golden-repeat.el --- make the golden for one "repeating task marked done" case  -*- lexical-binding: t -*-
;; Input:  <case>.before.org and <case>.cmd (`heading=N how=to:WORD [note=TEXT]', as tools/org-golden.el).
;; Output: <case>.after.org, <case>.message (Org's "Entry repeats: ..." echo, or empty) or <case>.error (the user-error text).
;; The clock is pinned to 2026-11-21 14:03 UTC by tools/org-golden-clock.el; y-or-n-p (the "10 intervals" question) answers yes.
(require 'org)
(require 'cl-lib)
(load (expand-file-name "org-golden-clock.el" (file-name-directory load-file-name)) nil t)

(defun ogr--cmd (file)
  (with-temp-buffer
    (insert-file-contents file)
    (let ((s (string-trim-right (buffer-string))))
      (unless (string-match "\\`heading=\\([0-9]+\\) how=\\(\\S-+\\)\\(?: note=\\(.*\\)\\)?\\'" s)
        (error "bad cmd %s" s))
      (list (string-to-number (match-string 1 s)) (match-string 2 s)
            (replace-regexp-in-string "\\\\n" "\n" (or (match-string 3 s) "") t t)))))

(defun ogr--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert (encode-coding-string text 'utf-8-unix))
      (write-region (point-min) (point-max) path nil 'silent))))

(defvar ogr--messages nil)
(advice-add 'message :before
            (lambda (fmt &rest args)
              (when (stringp fmt) (push (apply #'format-message fmt args) ogr--messages))))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmd (ogr--cmd (concat base ".cmd")))
         (idx (nth 0 cmd)) (how (nth 1 cmd)) (note (nth 2 cmd))
         (org-use-fast-todo-selection nil)
         (this-command 'org-todo) (last-command 'ignore)
         (err nil))
    (unless (string-prefix-p "to:" how) (error "bad how %s" how))
    (find-file before)
    (condition-case e
        (progn
          (goto-char (point-min))
          (let ((n 0) (found nil))
            (while (and (not found) (re-search-forward org-outline-regexp-bol nil t))
              (if (= n idx) (setq found t) (setq n (1+ n))))
            (unless found (error "no heading %d" idx))
            (beginning-of-line))
          (org-todo (substring how 3))
          (when org-log-setup
            (org-add-log-note)
            (when (equal (buffer-name) "*Org Note*")
              (cond ((equal note "-") (let ((org-note-abort t)) (org-store-log-note)))
                    (t (goto-char (point-max)) (insert note) (org-store-log-note))))))
      (user-error (setq err (error-message-string e))))
    (if err
        (ogr--write (concat base ".error") err)
      (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent)
      (ogr--write (concat base ".message")
                  (or (cl-find-if (lambda (m) (string-prefix-p "Entry repeats:" m)) ogr--messages) "")))
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
