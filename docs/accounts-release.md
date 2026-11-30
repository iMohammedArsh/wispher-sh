# Releasing accounts

Sign-in is mandatory. **An app built from this code cannot dictate until `api.wusla.co`
answers**, so do these in order, and don't install a new build on your own Mac before step 1.

1. Deploy the account server: `workers/accounts/README.md`, "First deployment" (Cloudflare
   D1, the `api` DNS record, Resend domain and key, secrets). Optional Google sign-in: create
   the OAuth clients, then fill `GOOGLE_DESKTOP_CLIENT_ID` and `GOOGLE_WEB_CLIENT_ID` in
   `crates/hams-core/src/account.rs` and in `wrangler.toml`.
2. Sign up with a real address. Check the code email arrives (not in spam), and that
   unsubscribe and <https://hams.wusla.co/account/delete/> work after step 3.
3. `npm run site:deploy`: the new privacy pages and the deletion page. Set their
   "Effective" date to the day you deploy.
4. Play Console: Data safety (email address, name, device ID; collected for account
   management and developer communications; encrypted in transit; user can delete) and the
   account deletion URL above.
5. Mac: bump the version past 0.2.0 (see the top of `scripts/release-macos.sh`), sign with
   "Hams Local Signing" (ad-hoc builds may ask for the login password after each update),
   then release. The update notes come from the last commit's subject.
6. Android: upload version 0.0.5 (code 6).

## Update notes

> Hams now asks you to sign in, with a code sent to your email. Your history, words and
> settings stay on your device and are not changed. What you say and type is never sent to
> your account. Once you are signed in, Hams works offline.
