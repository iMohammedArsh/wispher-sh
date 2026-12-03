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
  /** Sign-in emails a day, everyone together: keep it under the email plan's limit. */
  EMAIL_DAILY_MAX?: string;
  /** The app stores' reviewer login (secrets; off unless both are set). */
  REVIEW_EMAIL?: string;
  REVIEW_CODE?: string;
}
