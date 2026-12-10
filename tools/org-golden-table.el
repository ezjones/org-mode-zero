;;; org-golden-table.el --- make the .after.org + .after.point (or .error, or .answer for width) golden for one table case  -*- lexical-binding: t -*-
(require 'org)
(require 'org-table)
(require 'cl-lib)
(set-language-environment "UTF-8")
(prefer-coding-system 'utf-8-unix)

(defun ogt--cmd (file)
  "Return (LINE COL OP ARG) from `line=L col=C op=OP[:ARG]'. COL counts characters, from 0. ARG may hold spaces and tabs."
  (with-temp-buffer
    (let ((coding-system-for-read 'utf-8-unix))
      (insert-file-contents file))
    (let ((s (replace-regexp-in-string "[\n]+\\'" "" (buffer-string))))
      (unless (string-match "\\`line=\\([0-9]+\\) col=\\([0-9]+\\) op=\\([^:\n]+\\)\\(?::\\(.*\\)\\)?\\'" s)
        (error "bad cmd %s" s))
      (list (string-to-number (match-string 1 s)) (string-to-number (match-string 2 s))
            (match-string 3 s) (match-string 4 s)))))

(defun ogt--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert (encode-coding-string text 'utf-8-unix))
      (write-region (point-min) (point-max) path nil 'silent))))

(defun ogt--byte-point (before)
  "Point as a byte offset into the file's bytes: BOM and CR counted."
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

(defun ogt--line-start (n)
  (save-excursion (goto-char (point-min)) (forward-line (1- n)) (point)))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmd (ogt--cmd (concat base ".cmd")))
         (line (nth 0 cmd)) (col (nth 1 cmd)) (op (nth 2 cmd)) (arg (nth 3 cmd))
         (create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
         (org-startup-folded 'showeverything)
         (org-support-shift-select nil)
         ;; Fixed settings, so the output does not depend on the user's config.
         (tab-width 8) (indent-tabs-mode nil)
         (org-table-number-fraction 0.5)
         (org-table-auto-blank-field t)
         (org-table-tab-jumps-over-hlines t)
         (org-return-follows-link nil)
         (org-adapt-indentation nil)
         (prompt nil) (answer nil))
    (cl-letf* (((symbol-function 'y-or-n-p) (lambda (p) (setq prompt p) nil))
               ((symbol-function 'yes-or-no-p) (lambda (p) (setq prompt p) nil)))
      (condition-case err
          (progn
            (find-file before)
            (goto-char (point-min))
            (forward-line (1- line))
            (forward-char col)
            (cond
             ((equal op "align") (org-table-align))
             ((equal op "tab") (org-table-next-field))
             ((equal op "s-tab") (org-table-previous-field))
             ((equal op "ret") (org-return))
             ((equal op "insert-row") (org-table-insert-row (equal arg "below")))
             ((equal op "delete-row") (org-table-kill-row))
             ((equal op "insert-col") (org-table-insert-column))
             ((equal op "delete-col") (org-table-delete-column))
             ((equal op "move-row-up") (org-table-move-row t))
             ((equal op "move-row-down") (org-table-move-row nil))
             ((equal op "move-col-left") (org-table-move-column t))
             ((equal op "move-col-right") (org-table-move-column nil))
             ((equal op "hline") (org-table-insert-hline))
             ((equal op "hline-and-move") (org-table-hline-and-move))
             ((equal op "create") (org-table-create arg))
             ((equal op "convert-region")
              ;; ARG is FROM-TO, both 1-based line numbers: the region runs from the start of line FROM to the start of the line after TO (the end of the buffer for the last line).
              (unless (string-match "\\`\\([0-9]+\\)-\\([0-9]+\\)\\'" arg) (error "bad region %s" arg))
              (let ((from (ogt--line-start (string-to-number (match-string 1 arg))))
                    (to (save-excursion
                          (goto-char (ogt--line-start (string-to-number (match-string 2 arg))))
                          (forward-line 1) (point))))
                (goto-char from)
                (org-table-convert-region from to)))
             ((equal op "width")
              (setq answer (format "width=%d\n" (string-width arg))))
             (t (error "bad op %s" op)))
            (cond
             (prompt (ogt--write (concat base ".error") (format "prompt: %s\n" prompt)))
             ((equal op "width") (ogt--write (concat base ".answer") answer))
             (t (let ((coding-system-for-write (or buffer-file-coding-system 'utf-8-unix)))
                  (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent))
                (ogt--write (concat base ".after.point") (format "point=%d\n" (ogt--byte-point before))))))
        (error
         (ogt--write (concat base ".error") (format "%s\n" (error-message-string err))))))
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
