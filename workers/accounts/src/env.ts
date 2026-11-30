export interface Env {
  DB: D1Database;
  /** "dev" prints sign-in codes instead of emailing them. */
  ENV: string;
  CODE_PEPPER: string;
  UNSUBSCRIBE_KEY: string;
  RESEND_API_KEY: string;
  GOOGLE_WEB_CLIENT_ID: string;
  GOOGLE_DESKTOP_CLIENT_ID: string;
  GOOGLE_CLIENT_SECRET: string;
  /** The app stores' reviewer login (secrets; off unless both are set). */
  REVIEW_EMAIL?: string;
  REVIEW_CODE?: string;
}
