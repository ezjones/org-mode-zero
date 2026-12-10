;;; org-golden-outline.el --- make the .after.org (or .error) golden for one outline case  -*- lexical-binding: t -*-
(require 'org)
(require 'org-refile)
(require 'cl-lib)

(defun og--cmd (file)
  "Return (KIND N OP) from `heading=N op=OP' or `line=L op=OP'."
  (with-temp-buffer
    (insert-file-contents file)
    (let ((s (string-trim-right (buffer-string))))
      (unless (string-match "\\`\\(heading\\|line\\)=\\([0-9]+\\) op=\\(\\S-+\\)\\'" s)
        (error "bad cmd %s" s))
      (list (match-string 1 s) (string-to-number (match-string 2 s)) (match-string 3 s)))))

(defun og--goto-heading (n)
  (goto-char (point-min))
  (let ((i 0) (found nil))
    (while (and (not found) (re-search-forward org-outline-regexp-bol nil t))
      (if (= i n) (setq found t) (setq i (1+ i))))
    (unless found (error "no heading %d" n))
    (beginning-of-line)))

(defun og--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert text)
      (write-region (point-min) (point-max) path nil 'silent))))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmd (og--cmd (concat base ".cmd")))
         (kind (nth 0 cmd)) (n (nth 1 cmd)) (op (nth 2 cmd))
         (create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
         (org-bookmark-names-plist nil) (org-refile-keep nil)
         (org-refile-use-cache nil)
         (prompt nil))
    (cl-letf (((symbol-function 'y-or-n-p) (lambda (p) (setq prompt p) nil))
              ((symbol-function 'yes-or-no-p) (lambda (p) (setq prompt p) nil)))
      (condition-case err
          (progn
            (find-file before)
            (if (equal kind "heading")
                (og--goto-heading n)
              (goto-char (point-min)) (forward-line (1- n)))
            (cond
             ((equal op "promote") (org-do-promote))
             ((equal op "demote") (org-do-demote))
             ((equal op "promote-subtree") (org-promote-subtree))
             ((equal op "demote-subtree") (org-demote-subtree))
             ((equal op "up") (org-move-subtree-up))
             ((equal op "down") (org-move-subtree-down))
             ((equal op "insert-heading") (org-insert-heading-respect-content))
             ((equal op "insert-todo-heading") (org-insert-todo-heading-respect-content))
             ((string-prefix-p "refile:" op)
              (let ((pos (save-excursion
                           (og--goto-heading (string-to-number (substring op 7)))
                           (point))))
                (org-refile nil nil (list "t" (buffer-file-name) nil pos))))
             ((equal op "refile-top")
              (org-refile nil nil (list "f" (buffer-file-name) nil nil)))
             (t (error "bad op %s" op)))
            (if prompt
                (og--write (concat base ".error") (format "prompt: %s\n" prompt))
              (let ((coding-system-for-write (or buffer-file-coding-system 'utf-8-unix)))
                (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent))))
        (user-error
         (og--write (concat base ".error") (format "%s\n" (error-message-string err))))))
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
