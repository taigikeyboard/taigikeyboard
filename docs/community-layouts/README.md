# Community layouts

Custom keyboard layouts people made in the mobile app and shared, each as it was first submitted. One file per layout, named after its submission issue.

- **Submit** — on [taigikeyboard.tw/layout](https://taigikeyboard.tw/layout/), paste the share code (layout card → Share in the app's Layout tab), give the layout a name and a description, and open the GitHub issue the page fills in. A GitHub account is needed.
- **Recorded by** — `.github/workflows/layout-submission.yml` reads the issue (`tools/layouts/apply_submission.py`) and opens a pull request that adds the file, with the contributor as the commit author. The maintainer reviews and merges it.
- **Listed on** — [taigikeyboard.tw/layout](https://taigikeyboard.tw/layout/): the merge starts a site deploy (`.github/workflows/layout-store-deploy.yml`).
- **Edited or deleted** — by its contributor, signed in with GitHub on [taigikeyboard.tw/layout](https://taigikeyboard.tw/layout/). Those changes are kept in the website repository (`layout-edits/`); the file here stays as submitted.
- **Use one** — copy the share code from a file, then in the app's Layout tab tap the create card and paste it into the dialog's link field.

The workflow checks only that the share code holds a layout record; the app's own checks judge the layout on import (`docs/architecture/custom-layouts-roadmap.md` § Sharing).
