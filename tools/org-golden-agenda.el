;;; org-golden-agenda.el --- make the .golden (agenda rows) for one case  -*- lexical-binding: t -*-
;; Usage: emacs --batch -Q -l org -l tools/org-golden-agenda.el CASE.org   (the .sh wrapper does this)
(require 'org)
(require 'org-agenda)
(require 'cl-lib)
(load (expand-file-name "org-golden-clock.el" (file-name-directory load-file-name)) nil t)

(defun oga--args (file)
  "Alist of key=value lines from FILE, or nil."
  (when (file-exists-p file)
    (with-temp-buffer
      (insert-file-contents file)
      (let (r)
        (dolist (l (split-string (buffer-string) "\n" t))
          (when (string-match "\\`\\([a-z]+\\)=\\(.*\\)\\'" l)
            (push (cons (match-string 1 l) (match-string 2 l)) r)))
        r))))

(defun oga--span (s)
  (cond ((null s) 'week)
        ((string-match-p "\\`[0-9]+\\'" s) (string-to-number s))
        (t (intern s))))

(defun oga--clean (s) (replace-regexp-in-string "[\t\n]" " " s))

(defun golden-run (input)
  (let* ((base (file-name-sans-extension input))
         (args (oga--args (concat base ".args")))
         (span (oga--span (cdr (assoc "span" args))))
         (start (cdr (assoc "start" args)))
         (org-agenda-files (list input))
         (org-agenda-start-on-weekday 1)
         (org-agenda-span span)
         (org-agenda-use-time-grid nil)
         (org-agenda-window-setup 'current-window)
         (org-agenda-prefix-format '((agenda . "%t") (todo . "") (tags . "") (search . "")))
         (org-agenda-sticky nil)
         (rows nil))
    (org-agenda-list nil start span)
    (with-current-buffer org-agenda-buffer-name
      (goto-char (point-min))
      (while (not (eobp))
        (let* ((p (text-properties-at (point)))
               (m (plist-get p 'org-hd-marker)))
          (when m
            (let* ((line (buffer-substring-no-properties (line-beginning-position) (line-end-position)))
                   (extra (or (plist-get p 'extra) ""))
                   (pos (and (> (length extra) 0) (string-search extra line)))
                   ;; the time is what %t put before the leader, or before the text
                   (txt (substring-no-properties (or (plist-get p 'txt) "")))
                   (pre (substring line 0 (or pos (string-search txt line) 0)))
                   (time (string-trim (replace-regexp-in-string "\\.\\.+" "" pre)))
                   (date (calendar-gregorian-from-absolute (plist-get p 'day)))
                   (hc (with-current-buffer (marker-buffer m)
                         (save-excursion (goto-char m) (org-heading-components)))))
              (push (mapconcat #'oga--clean
                               (list (format "%04d-%02d-%02d" (nth 2 date) (nth 0 date) (nth 1 date))
                                     (or (plist-get p 'type) "")
                                     (string-trim-right extra)
                                     (or (nth 2 hc) "")
                                     (or (nth 4 hc) "")
                                     time)
                               "\t")
                    rows))))
        (forward-line 1)))
    (with-temp-buffer
      (let ((coding-system-for-write 'utf-8-unix))
        (dolist (r (nreverse rows)) (insert r "\n"))
        (write-region (point-min) (point-max) (concat base ".golden") nil 'silent)))))


;;; --match mode (OGA_MODE=match, the .sh wrapper's --match): the headings `org-map-entries' finds for each
;;; match string in CASE.matches, written to CASE.golden as `match<TAB>title | title ...' (file order, tags inherited
;;; as Org does by default, done headings included) or `match<TAB>ERROR: text' when Org signals an error.
(defun golden-match-run (input)
  (let* ((base (file-name-sans-extension input))
         (matches (with-temp-buffer (insert-file-contents (concat base ".matches"))
                                    (split-string (buffer-string) "\n" t)))
         (out nil))
    (with-current-buffer (find-file-noselect input)
      (org-mode)
      (dolist (m matches)
        (push (condition-case err
                  (let ((titles (org-map-entries (lambda () (nth 4 (org-heading-components))) m)))
                    (concat m "\t" (mapconcat #'oga--clean titles " | ")))
                (error (concat m "\tERROR: " (oga--clean (error-message-string err)))))
              out)))
    (with-temp-buffer
      (let ((coding-system-for-write 'utf-8-unix))
        (dolist (r (nreverse out)) (insert r "\n"))
        (write-region (point-min) (point-max) (concat base ".golden") nil 'silent)))))

(if (equal (getenv "OGA_MODE") "match")
    (golden-match-run (expand-file-name (car command-line-args-left)))
  (golden-run (expand-file-name (car command-line-args-left))))
(setq command-line-args-left nil)
