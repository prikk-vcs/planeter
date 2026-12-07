# The pages look

**What it shows:** the account pages in a real browser. In headless Chromium: sign in with a password; make a token and use it from `curl` (a
private repository is created and read, 201 and 200; the same read without the token is 404); revoke the token (refused); change the password (the
other sign-in ends, the old password no longer signs in); end another sign-in (that browser is signed out, this one stays); read the log. **English
with the keyboard only** (Tab, Enter, the arrow keys and Space; the focus outline is printed at each stop), **Japanese** by the language cookie
`planeter_lang`. It saves `NAME.txt` and `NAME.png` for each page and exits 1 if one of the expectations above is not met. A person reads the
screenshots: the look says what happened, not whether a page is good.

```sh
python3 -I tools/pages-look/pages_look.py SCRATCH OUT --image IMAGE          # rootless Podman; the image is left alone
python3 -I tools/pages-look/pages_look.py SCRATCH OUT --binary target/debug/planeter --chromium google-chrome   # needs prikk and bwrap on PATH
python3 -I tools/pages-look/pages_look.py SCRATCH OUT --binary ... --width 320                # a narrow window
python3 -I tools/pages-look/pages_look.py SCRATCH OUT --binary ... --width 1100 --zoom 200    # page zoom 200 %
```

**Nothing is added to any trust store**: the browser accepts the throw-away certificate by the hash of its key (`tools/browser-gate/browser.py`),
`*.test` is mapped to this machine by the browser, and `curl` is given the authority for its one call. `--image` makes one container and one
volume by its own name and removes them; it never removes the image and never prunes. CI runs the binary form beside `browser-gate`, in the build
job, on the disposable runner. Standard library Python, `openssl`, `curl`.
