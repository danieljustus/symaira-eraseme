# Breach provider fixtures

Offline, documentation-derived fixtures for the provider parsers. No fixture was
captured from a live lookup and none contains personal data.

- `xposed_found.json`, `xposed_not_found.json` and `xposed_check_email.json`
  follow the field names and response shapes documented at
  <https://xposedornot.com/api_doc> (MIT-licensed API source:
  <https://github.com/XposedOrNot/XposedOrNot-API>). Fields include
  `ExposedBreaches.breaches_details[]`, `breach`, `details`, `domain`,
  `password_risk`, `breached_date` (alias `xposed_date`), `xposed_data`,
  `xposed_records`, and the `check-email` shape (`status`, `breaks`, `email`).
  Record values are illustrative sample metadata (including commonly cited
  public breach facts such as Adobe 2013 and LinkedIn 2012) used to exercise
  the documented schema, not recorded API responses.
- `hibp_found.json` follows the HIBP API v3 breach object fields documented at
  <https://haveibeenpwned.com/API/v3> (`Name`, `Title`, `Domain`, `BreachDate`,
  `PwnCount`, `Description`, `DataClasses` and other documented metadata). The
  records are sample metadata for the parser tests, not recorded responses.
