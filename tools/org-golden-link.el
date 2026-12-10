;;; org-golden-link.el --- Emacs 30.2 goldens for link parsing and search  -*- lexical-binding: t -*-
(require 'org)
(require 'org-element)
(require 'cl-lib)

(defun ogl--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert text)
      (write-region (point-min) (point-max) path nil 'silent))))

(defun ogl--field (s) (if (or (null s) (equal s "")) "-" s))

(defun ogl-parse (file out)
  "Run `org-element-link-parser' at each [[ in FILE; write type TAB path TAB search per link to OUT."
  (let ((create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
        (lines nil))
    (find-file file)
    (org-mode)
    (goto-char (point-min))
    (while (search-forward "[[" nil t)
      (goto-char (match-beginning 0))
      (let ((l (org-element-link-parser)))
        (push (format "%s\t%s\t%s"
                      (ogl--field (org-element-property :type l))
                      (ogl--field (org-element-property :path l))
                      (ogl--field (org-element-property :search-option l)))
              lines))
      (forward-char 2))
    (ogl--write out (concat (mapconcat #'identity (nreverse lines) "\n") "\n"))))

(defun ogl-search (file cmd out)
  "For each line S of CMD run `org-link-search' from `point-min' in FILE; write LINE heading|text or error: MSG."
  (let ((create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
        (org-link-search-must-match-exact-headline t)
        (lines nil))
    (find-file file)
    (org-mode)
    (with-temp-buffer
      (insert-file-contents cmd)
      (goto-char (point-min))
      (while (not (eobp))
        (let ((s (buffer-substring-no-properties (line-beginning-position) (line-end-position)))
              (res nil))
          (with-current-buffer (find-buffer-visiting file)
            (cl-letf (((symbol-function 'y-or-n-p) (lambda (_p) nil))
                      ((symbol-function 'yes-or-no-p) (lambda (_p) nil)))
              (widen)
              (goto-char (point-min))
              (setq res
                    (condition-case err
                        (progn (org-link-search s)
                               (format "%d %s" (line-number-at-pos)
                                       (if (save-excursion (beginning-of-line) (looking-at-p org-outline-regexp-bol))
                                           "heading" "text")))
                      (error (format "error: %s" (error-message-string err)))))))
          (push res lines))
        (forward-line 1)))
    (ogl--write out (concat (mapconcat #'identity (nreverse lines) "\n") "\n"))))
