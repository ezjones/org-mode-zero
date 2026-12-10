;;; org-golden-property.el --- make the .after.org (or .error) golden for one file-property case  -*- lexical-binding: t -*-
(require 'org)
(require 'cl-lib)

(defun og--heading (file)
  "The N of an optional first line `heading N' in FILE, else nil."
  (with-temp-buffer
    (insert-file-contents file)
    (when (looking-at "heading \\([0-9]+\\)$") (string-to-number (match-string 1)))))

(defun og--cmds (file)
  "Return a list of (OP KEY VALUE) from lines `set KEY value' / `delete KEY'."
  (with-temp-buffer
    (insert-file-contents file)
    (mapcar (lambda (l)
              (cond ((string-match "\\`heading [0-9]+\\'" l) nil)
                    ((string-match "\\`set \\(\\S-+\\) \\(.*\\)\\'" l)
                     (list 'set (match-string 1 l) (match-string 2 l)))
                    ((string-match "\\`delete \\(\\S-+\\)\\'" l)
                     (list 'delete (match-string 1 l) nil))
                    (t (error "bad cmd line %s" l))))
            (split-string (buffer-string) "\n" t))))

(defun og--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert text)
      (write-region (point-min) (point-max) path nil 'silent))))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmds (og--cmds (concat base ".cmd")))
         (hn (og--heading (concat base ".cmd")))
         (create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
         (prompt nil))
    (cl-letf (((symbol-function 'y-or-n-p) (lambda (p) (setq prompt p) nil))
              ((symbol-function 'yes-or-no-p) (lambda (p) (setq prompt p) nil)))
      (condition-case err
          (progn
            (find-file before)
            (dolist (c (delq nil cmds))
              (goto-char (point-min))
              (when hn
                (re-search-forward org-outline-regexp-bol nil t hn)
                (beginning-of-line))
              (if (eq (nth 0 c) 'set)
                  (org-set-property (nth 1 c) (nth 2 c))
                (org-delete-property (nth 1 c))))
            (if prompt
                (og--write (concat base ".error") (format "prompt: %s\n" prompt))
              (let ((coding-system-for-write (or buffer-file-coding-system 'utf-8-unix)))
                (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent))))
        (error
         (og--write (concat base ".error") (format "%s\n" (error-message-string err))))))
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
