;;; org-golden-date.el --- make the .after.org + .after.point (or .error) golden for one date/planning/priority case  -*- lexical-binding: t -*-
(require 'org)
(require 'cl-lib)

(defun ogd--cmd (file)
  "Return (LINE COL OP ARG) from `line=L col=C op=OP[:ARG]'. COL counts characters, from 0. ARG may hold spaces."
  (with-temp-buffer
    (insert-file-contents file)
    (let ((s (string-trim-right (buffer-string))))
      (unless (string-match "\\`line=\\([0-9]+\\) col=\\([0-9]+\\) op=\\([^:\n]+\\)\\(?::\\(.*\\)\\)?\\'" s)
        (error "bad cmd %s" s))
      (list (string-to-number (match-string 1 s)) (string-to-number (match-string 2 s))
            (match-string 3 s) (match-string 4 s)))))

(defun ogd--write (path text)
  (with-temp-buffer
    (let ((coding-system-for-write 'no-conversion))
      (set-buffer-multibyte nil)
      (insert (encode-coding-string text 'utf-8-unix))
      (write-region (point-min) (point-max) path nil 'silent))))

(defun ogd--byte-point (before)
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

(defvar ogd--input nil "The answer fed to `org-read-date' as its FROM-STRING.")

(defun ogd--read-date-advice (orig with-time to-time _from-string &rest rest)
  "Feed `ogd--input' as FROM-STRING so nothing is read from a terminal."
  (apply orig with-time to-time ogd--input rest))

(defun golden-run (before)
  (let* ((base (substring before 0 (- (length before) (length ".before.org"))))
         (cmd (ogd--cmd (concat base ".cmd")))
         (line (nth 0 cmd)) (col (nth 1 cmd)) (op (nth 2 cmd)) (arg (nth 3 cmd))
         (create-lockfiles ()) (make-backup-files nil) (auto-save-default nil)
         (org-startup-folded 'showeverything)
         (org-support-shift-select nil)
         (fixed (encode-time (list 0 0 10 21 11 2026 nil nil t)))
         (prompt nil) (answer nil)
         (ogd--input (or arg "")))
    (advice-add 'org-read-date :around #'ogd--read-date-advice)
    (cl-letf* ((real-decode (symbol-function (quote decode-time)))
               (real-format (symbol-function (quote format-time-string)))
               ((symbol-function 'y-or-n-p) (lambda (p) (setq prompt p) nil))
              ((symbol-function 'yes-or-no-p) (lambda (p) (setq prompt p) nil))
              ;; A nil TIME means the real clock inside the C primitives: pin it to the fixed now too.
              ((symbol-function 'decode-time)
               (lambda (&optional time &rest r) (apply real-decode (or time fixed) r)))
              ((symbol-function 'format-time-string)
               (lambda (fmt &optional time &rest r) (apply real-format fmt (or time fixed) r)))
              ((symbol-function 'current-time) (lambda (&rest _) fixed))
              ;; `org-today' reads the real clock through `time-since' (a nil time), bypassing `current-time'.
              ((symbol-function 'time-since) (lambda (time) (time-subtract fixed time))))
      (condition-case err
          (progn
            (find-file before)
            (goto-char (point-min))
            (forward-line (1- line))
            (forward-char col)
            (cond
             ((equal op "shift")
              (pcase arg
                ("up" (org-shiftup)) ("down" (org-shiftdown))
                ("left" (org-shiftleft)) ("right" (org-shiftright))
                (_ (error "bad shift %s" arg))))
             ((equal op "read-date")
              (setq answer (org-read-date nil nil arg))
              (org-time-stamp nil))
             ((equal op "insert-ts") (setq ogd--input "") (org-time-stamp nil))
             ((equal op "insert-ts-inactive") (org-time-stamp-inactive nil))
             ((equal op "schedule") (org-schedule nil))
             ((equal op "deadline") (org-deadline nil))
             ((equal op "unschedule") (org-schedule '(4)))
             ((equal op "priority-up") (org-priority 'up))
             ((equal op "priority-down") (org-priority 'down))
             ((equal op "priority") (org-priority (if (equal arg "space") ?\s (string-to-char arg))))
             (t (error "bad op %s" op)))
            (if prompt
                (ogd--write (concat base ".error") (format "prompt: %s\n" prompt))
              (let ((coding-system-for-write (or buffer-file-coding-system 'utf-8-unix)))
                (write-region (point-min) (point-max) (concat base ".after.org") nil 'silent))
              (when answer (ogd--write (concat base ".answer") (format "answer=%s\n" answer)))
              (ogd--write (concat base ".after.point") (format "point=%d\n" (ogd--byte-point before)))))
        (error
         (ogd--write (concat base ".error") (format "%s\n" (error-message-string err))))))
    (advice-remove 'org-read-date #'ogd--read-date-advice)
    (set-buffer-modified-p nil)))

(golden-run (expand-file-name (car command-line-args-left)))
(setq command-line-args-left nil)
