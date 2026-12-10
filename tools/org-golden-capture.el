;;; org-golden-capture.el --- make the golden for one org-capture case  -*- lexical-binding: t -*-
;; Input:  <case>.before.org (the target file as it is before; empty file = empty target) and <case>.spec.
;; Output: <case>.after.org, the target buffer after `org-capture' finalized and saved it; or <case>.error (Org's error text) when Org refuses.
;; The clock is pinned to 2026-11-21 14:03 UTC (a Saturday) by tools/org-golden-clock.el.
;;
;; <case>.spec: one `key=value' per line; `\n' and `\t' in a value are a newline and a tab; blank lines and `#' lines are ignored.
;;   target=file | headline:TEXT | olp:A/B/C | datetree      Org's `file', `file+headline', `file+olp', `file+datetree' on the target file
;;   kind=entry|item|checkitem|plain                         (default entry)
;;   template=TEXT                                           the template body, e.g. `* %?%i\n'
;;   initial=TEXT                                            what %i expands to (the selection when capture started); default empty
;;   prepend=1                                               :prepend t (default off)
;;   empty-lines=N | empty-lines-before=N | empty-lines-after=N   Org's options of the same name (default 0)
;; The place keys map to the Rust `Place { target, kind, prepend, empty_lines_before, empty_lines_after }`;
;; `empty-lines=N` sets both sides.  Today is the pinned 2026-11-21.
(require 'org)
(require 'org-capture)
(require 'cl-lib)
(load (expand-file-name "org-golden-clock.el" (file-name-directory load-file-name)) nil t)

(defun ogc--unescape (s)
  (replace-regexp-in-string "\\\\[nt]" (lambda (m) (if (equal m "\\n") "\n" "\t")) s t t))

(defun ogc--spec (file)
  (let (alist)
    (with-temp-buffer
      (insert-file-contents file)
      (dolist (l (split-string (buffer-string) "\n" t))
        (unless (string-prefix-p "#" l)
          (unless (string-match "\\`\\([a-z-]+\\)=\\(.*\\)\\'" l) (error "bad spec line %S" l))
          (push (cons (match-string 1 l) (ogc--unescape (match-string 2 l))) alist))))
    alist))

(defun ogc--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert (encode-coding-string text 'utf-8-unix))
      (write-region (point-min) (point-max) path nil 'silent))))

(defun golden-run (before target)
  "BEFORE is the case's .before.org; TARGET a scratch copy in the driver's temp dir that capture writes."
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (spec (ogc--spec (concat base ".spec")))
         (get (lambda (k &optional d) (or (cdr (assoc k spec)) d)))
         (tgt (funcall get "target"))
         (kind (intern (funcall get "kind" "entry")))
         (target-form
          (cond ((equal tgt "file") `(file ,target))
                ((string-prefix-p "headline:" tgt) `(file+headline ,target ,(substring tgt 9)))
                ((string-prefix-p "olp:" tgt) `(file+olp ,target ,@(split-string (substring tgt 4) "/")))
                ((equal tgt "datetree") `(file+datetree ,target))
                (t (error "bad target %S" tgt))))
         (opts (append
                (when (equal (funcall get "prepend") "1") '(:prepend t))
                (when (funcall get "empty-lines")
                  (list :empty-lines (string-to-number (funcall get "empty-lines"))))
                (when (funcall get "empty-lines-before")
                  (list :empty-lines-before (string-to-number (funcall get "empty-lines-before"))))
                (when (funcall get "empty-lines-after")
                  (list :empty-lines-after (string-to-number (funcall get "empty-lines-after"))))))
         (org-capture-templates `(("t" "t" ,kind ,target-form ,(funcall get "template") ,@opts)))
         (org-capture-initial (funcall get "initial" ""))
         (org-default-notes-file target)
         (org-capture-bookmark nil)
         (org-startup-folded nil))
    (copy-file before target t)
    (condition-case e
        (progn
          (org-capture nil "t")
          (org-capture-finalize)
          (let ((buf (find-buffer-visiting target)))
            (unless buf (error "target buffer not open"))
            (with-current-buffer buf
              (save-buffer)
              (set-buffer-modified-p nil)))
          (copy-file target (concat base ".after.org") t))
      ;; Org refuses (e.g. file+olp with a missing level): the message is the golden, the target is untouched.
      (error (ogc--write (concat base ".error") (error-message-string e))))))

(golden-run (expand-file-name (car command-line-args-left)) (expand-file-name (cadr command-line-args-left)))
(setq command-line-args-left nil)
