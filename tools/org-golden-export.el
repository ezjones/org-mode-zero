;;; org-golden-export.el --- Emacs 30.2 goldens for what Org exports  -*- lexical-binding: t -*-
;; A backend `en-golden' (no parent) dumps Org's pruned export tree.  `org_export::ir::dump'
;; writes the same format.  Run through tools/org-golden-export.sh.
;;
;; One line per block, two spaces of indent per nesting level, no blank lines, UTF-8, LF.
;;  TITLE <inl>       always the first line; "TITLE" alone for a file with no #+TITLE (Org does
;;                    not use the file name); a subtree's title is transcoded like any <inl>
;;  H<n> <inl>        n = Org's relative level; the heading's contents follow, NOT indented
;;  P <inl>
;;  UL / OL / DL      items indented below
;;  LI [ ] <inl>      the item's first paragraph is on the LI line (after the checkbox
;;                    "[ ] ", "[X] ", "[-] "); every other child is indented below.  A
;;                    [@n] counter is not dumped.
;;  DT <inl>          first child of a descriptive item; its description is then a P child
;;                    (the LI line holds only the checkbox, if any)
;;  QUOTE / CENTER    children indented below
;;  VERSE <inl>       one line: newlines are ⏎, indentation kept, trailing newlines cut
;;  CODE <lang|-> <text> / EXAMPLE <text> / RAW <backend> <text>
;;                    every newline is ⏎, the final one included
;;  TABLE > TR head|body > TD <inl>   (an empty cell is "TD"); rule and cookie rows are gone
;;  HR
;; A special block has no line: its contents stand where it stood.
;; RAW is written for html (also from #+HTML:), md and markdown, the backend lower-cased and not
;; normalised; other backends' export blocks are dropped.
;; <inl>: runs of blanks and newlines become one space (inside [c:..] too, not in VERSE), trimmed
;; at the block's edges.  [b:..] [i:..] [u:..] [s:..] [c:..] [a <href>|..] [img <src>] [br].
;; href: web:<whole url> (http, https, mailto), file:<path as written>, #<anchor>.  The anchor
;; is the heading's CUSTOM_ID, else ID, else h-<index of the headline in the file, from 0>.
;; A link that resolves nowhere, or of any other type, is its description (else its raw link).
;; A footnote reference is [fn <n>], n = Org's footnote number.  Definitions are not written in
;; place: the dump ends with one "FN <n> <inl>" line per definition, in reference order.
(require 'org)
(require 'ox)
(require 'org-id)
(require 'cl-lib)

(defvar oge--titles (make-hash-table :test #'equal)
  "Raw heading title -> index in the source file (fixture titles that are link targets are unique).")

(defun oge--oneline (s) (replace-regexp-in-string "\n" "⏎" s t t))

(defun oge--inline (s)
  (string-trim (replace-regexp-in-string "[ \t\n\r]+" " " (or s "")) " " " "))

(defun oge--line (tag text)
  (if (equal text "") tag (concat tag " " text)))

(defun oge--indent (s)
  (replace-regexp-in-string "^\\(.\\)" "  \\1" (or s "")))

(defun oge--block (tag contents)
  (concat tag "\n" (oge--indent contents)))

(defun oge--footnote-reference (ref _contents info)
  (format "[fn %d]" (org-export-get-footnote-number ref info)))

(defun oge--footnotes (info)
  (mapconcat
   (lambda (entry)
     (let ((text (replace-regexp-in-string
                  "^P " "" (org-export-data (nth 2 entry) info))))
       (concat (oge--line (format "FN %d" (car entry)) (oge--inline text)) "\n")))
   (org-export-collect-footnote-definitions info)
   ""))

(defun oge--template (contents info)
  (let ((title (oge--inline (org-export-data (plist-get info :title) info))))
    (replace-regexp-in-string
     "\n\n+" "\n" (concat (oge--line "TITLE" title) "\n" (or contents "") "\n"
                          (oge--footnotes info)))))

(defun oge--headline (headline contents info)
  ;; The three option checks let a file's #+OPTIONS: line show in the dump.
  (let* ((todo (and (plist-get info :with-todo-keywords)
                    (org-element-property :todo-keyword headline)))
         (prio (and (plist-get info :with-priority)
                    (org-element-property :priority headline)))
         (tags (and (plist-get info :with-tags)
                    (org-export-get-tags headline info)))
         (title (oge--inline (org-export-data (org-element-property :title headline) info))))
    (concat (oge--line (format "H%d" (org-export-get-relative-level headline info))
                       (string-join
                        (delq nil (list (and todo (substring-no-properties todo))
                                        (and prio (format "[#%c]" prio))
                                        (and (not (equal title "")) title)
                                        (and tags (concat ":" (string-join tags ":") ":"))))
                        " "))
            "\n" (or contents ""))))

(defun oge--section (_e contents _info) (or contents ""))

(defun oge--paragraph (_e contents _info)
  (let ((s (oge--inline contents)))
    (unless (equal s "") (concat "P " s))))

(defun oge--plain-list (list contents _info)
  (oge--block (pcase (org-element-property :type list)
                ('ordered "OL") ('descriptive "DL") (_ "UL"))
              contents))

(defun oge--item (item contents info)
  (let* ((box (pcase (org-element-property :checkbox item)
                ('on "[X]") ('off "[ ]") ('trans "[-]")))
         (tag (org-element-property :tag item))
         (term (and tag (oge--inline (org-export-data tag info))))
         (body (replace-regexp-in-string "\n\n+" "\n" (or contents "")))
         (head ""))
    (when (and (not term)
               (eq (org-element-type (car (org-element-contents item))) 'paragraph)
               (string-match "\\`P \\(.*\\)\n?" body))
      (setq head (match-string 1 body)
            body (substring body (match-end 0))))
    (concat (string-join (delq nil (list "LI" box (and (not (equal head "")) head))) " ")
            "\n"
            (oge--indent (concat (and term (concat (oge--line "DT" term) "\n")) body)))))

(defun oge--quote (_e contents _info) (oge--block "QUOTE" contents))
(defun oge--center (_e contents _info) (oge--block "CENTER" contents))
(defun oge--special (_e contents _info) (or contents ""))

(defun oge--verse (_e contents _info)
  (concat "VERSE " (oge--oneline (replace-regexp-in-string "\n+\\'" "" (or contents "")))))

(defun oge--newline-ended (s)
  (if (string-suffix-p "\n" s) s (concat s "\n")))

(defun oge--src (e _contents info)
  (format "CODE %s %s" (or (org-element-property :language e) "-")
          (oge--oneline (org-export-format-code-default e info))))

(defun oge--example (e _contents info)
  (concat "EXAMPLE " (oge--oneline (org-export-format-code-default e info))))

(defun oge--fixed-width (e _contents _info)
  (concat "EXAMPLE " (oge--oneline (oge--newline-ended
                                    (org-remove-indentation (org-element-property :value e))))))

(defun oge--raw (backend value)
  (let ((b (downcase backend)))
    (when (member b '("html" "md" "markdown"))
      (concat "RAW " b " " (oge--oneline (oge--newline-ended value))))))

(defun oge--export-block (e _contents _info)
  (oge--raw (org-element-property :type e) (org-element-property :value e)))

(defun oge--keyword (e _contents _info)
  (when (equal (org-element-property :key e) "HTML")
    (oge--raw "html" (org-element-property :value e))))

(defun oge--table (_e contents _info) (oge--block "TABLE" contents))

(defun oge--table-row (row contents info)
  (when (eq (org-element-property :type row) 'standard)
    (oge--block (if (and (org-export-table-has-header-p
                          (org-element-lineage row '(table)) info)
                         (eql (org-export-table-row-group row info) 1))
                    "TR head" "TR body")
                contents)))

(defun oge--table-cell (_e contents _info)
  ;; A cell is an object: Org adds no newline of its own.
  (concat (oge--line "TD" (oge--inline contents)) "\n"))

(defun oge--rule (_e _contents _info) "HR")
(defun oge--drop (_e _contents _info) nil)

(defun oge--bold (_o c _i) (format "[b:%s]" (or c "")))
(defun oge--italic (_o c _i) (format "[i:%s]" (or c "")))
(defun oge--underline (_o c _i) (format "[u:%s]" (or c "")))
(defun oge--strike (_o c _i) (format "[s:%s]" (or c "")))
(defun oge--code (o _c _i) (format "[c:%s]" (org-element-property :value o)))
(defun oge--br (_o _c _i) "[br]")
(defun oge--plain-text (text _info) text)

(defun oge--anchor (headline)
  (or (org-element-property :CUSTOM_ID headline)
      (org-element-property :ID headline)
      (format "h-%d" (gethash (org-element-property :raw-value headline) oge--titles))))

(defun oge--link (link desc info)
  (let* ((type (org-element-property :type link))
         (path (org-element-property :path link))
         (raw (org-element-property :raw-link link))
         (desc (org-string-nw-p desc))
         (to (lambda (href &optional text)
               (format "[a %s|%s]" href (or desc text raw)))))
    (cond
     ((org-export-inline-image-p link) (format "[img %s]" path))
     ((member type '("http" "https" "mailto")) (funcall to (concat "web:" type ":" path)))
     ((equal type "file") (funcall to (concat "file:" path)))
     ((member type '("fuzzy" "custom-id" "id"))
      (condition-case nil
          (let ((dest (if (equal type "fuzzy")
                          (org-export-resolve-fuzzy-link link info)
                        (org-export-resolve-id-link link info))))
            (cond
             ((eq (org-element-type dest) 'headline)
              (funcall to (concat "#" (oge--anchor dest))
                       (oge--inline (org-export-data (org-element-property :title dest) info))))
             ;; An id not in the export tree falls back to a file name; our own file
             ;; means the heading was pruned, so the link is unresolved.
             ((and (stringp dest)
                   (not (file-equal-p dest (plist-get info :input-file))))
              (funcall to (concat "file:" dest)))
             (t (or desc raw))))
        (org-link-broken (or desc raw))))
     (t (or desc raw)))))

(defun oge--fallback-element (e contents _info)
  (or contents (concat "P " (oge--inline (org-element-interpret-data e)))))

(defun oge--fallback-object (o _contents _info)
  (string-trim-right (org-element-interpret-data o)))

(defun oge--transcoders ()
  (let ((own '((template . oge--template) (headline . oge--headline) (section . oge--section)
               (paragraph . oge--paragraph) (plain-list . oge--plain-list) (item . oge--item)
               (quote-block . oge--quote) (center-block . oge--center)
               (special-block . oge--special) (verse-block . oge--verse)
               (src-block . oge--src) (example-block . oge--example)
               (fixed-width . oge--fixed-width) (export-block . oge--export-block)
               (keyword . oge--keyword) (table . oge--table) (table-row . oge--table-row)
               (table-cell . oge--table-cell) (horizontal-rule . oge--rule)
               ;; No Org backend writes these in place.
               (comment . oge--drop) (comment-block . oge--drop) (babel-call . oge--drop)
               (footnote-definition . oge--drop)
               (bold . oge--bold) (italic . oge--italic) (underline . oge--underline)
               (strike-through . oge--strike) (code . oge--code) (verbatim . oge--code)
               (line-break . oge--br) (link . oge--link) (plain-text . oge--plain-text)
               (footnote-reference . oge--footnote-reference))))
    ;; Everything else is visible, so that only Org's own pruning can make it vanish.
    (dolist (type org-element-all-elements)
      (unless (assq type own) (push (cons type #'oge--fallback-element) own)))
    (dolist (type org-element-all-objects)
      (unless (assq type own) (push (cons type #'oge--fallback-object) own)))
    own))

(org-export-define-backend 'en-golden (oge--transcoders))

;; The plan's fixed options (a file's #+OPTIONS: line still overrides them, as in Org).
(defconst oge--options
  '(:with-todo-keywords nil :with-priority nil :with-tags nil :with-statistics-cookies nil
    :with-planning nil :with-drawers nil :with-properties nil :with-clocks nil :with-toc nil
    :section-numbers nil :with-sub-superscript nil :with-entities nil :with-special-strings nil
    :with-smart-quotes nil :with-footnotes t :with-timestamps t :with-emphasize t
    :headline-levels 1000 :with-archived-trees headline))

(defun oge--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert (encode-coding-string text 'utf-8))
      (write-region (point-min) (point-max) path nil 'silent))))

(defun oge-export (file out &optional line)
  "Dump Org's export of FILE to OUT; with LINE, of the subtree at that line."
  (let ((create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
        (enable-local-variables nil) (enable-local-eval nil)
        (user-full-name "Golden Author") (user-mail-address "golden@example.invalid")
        (org-export-use-babel nil) (org-confirm-babel-evaluate t)
        (org-export-allow-bind-keywords nil) (org-export-with-broken-links 'mark)
        ;; An unknown id makes Org rescan and save its id file: keep that in the temp HOME.
        (org-id-locations-file (expand-file-name "org-id-locations" (getenv "HOME")))
        (org-agenda-files nil) (org-id-extra-files nil))
    (set-buffer (find-file-noselect file))
    (org-mode)
    (clrhash oge--titles)
    (let ((n 0))
      (org-element-map (org-element-parse-buffer) 'headline
        (lambda (h)
          (puthash (org-element-property :raw-value h) n oge--titles)
          (setq n (1+ n)))))
    (goto-char (point-min))
    (when line (forward-line (1- line)))
    (oge--write out (org-export-as 'en-golden (and line t) nil nil oge--options))))
