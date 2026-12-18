"use strict";

function openUpdateSettings() {
  byId("btn-settings").click();
  byId("update-settings").scrollIntoView({ block: "start" });
  byId("set-updates").focus({ preventScroll: true });
}

function wireUpdates() {
  const banner = byId("update-banner");
  const status = byId("update-status");
  const check = byId("update-check");
  const install = byId("update-install");
  const releases = byId("update-releases");
  const dialog = byId("update-confirm");
  const progress = byId("update-progress");
  const step = byId("update-step");
  const ignoredKey = "fx-update-ignored";
  let offer = null;
  let timer, deferred, ignored;
  try { ignored = localStorage.getItem(ignoredKey); } catch { /* stockage indisponible */ }

  function setBusy(busy) {
    check.disabled = install.disabled = releases.disabled = busy;
    if (busy) status.classList.remove("data-status-error");
  }

  function showError(message) {
    status.classList.add("data-status-error");
    status.textContent = message;
  }

  async function checkUpdate(manual = false) {
    if (check.disabled || dialog.open || (!manual && settings.updates !== "on")) return;
    setBusy(true);
    status.textContent = "Recherche de mises à jour sur GitHub…";
    try {
      offer = await api.checkUpdate();
      install.hidden = !offer?.installable;
      releases.textContent = offer ? "Notes et téléchargement sur GitHub" : "Voir les versions sur GitHub";
      if (!offer) {
        status.textContent = "Factur-X Reader est à jour.";
        banner.hidden = true;
        return;
      }
      install.textContent = "Installer " + offer.version + "…";
      const message = (offer.prerelease ? "Préversion " : "Version ") + offer.version + " disponible.";
      status.textContent = message + (offer.installable ? "" : " Téléchargez-la sur GitHub pour l’installer manuellement.");
      byId("update-available").textContent = message;
      // Le report et l’exclusion ne s’appliquent qu’au bandeau automatique.
      banner.hidden = manual || settings.updates !== "on" || offer.version === deferred || offer.version === ignored;
    } catch (error) {
      // Conserver l’offre précédente si GitHub devient indisponible.
      showError("Vérification impossible. " + (error?.message || error) +
        (offer ? " La dernière version détectée est la " + offer.version + "." : ""));
    } finally {
      setBusy(false);
    }
  }

  function scheduleChecks() {
    clearInterval(timer);
    if (settings.updates !== "on") { banner.hidden = true; return; }
    timer = setInterval(checkUpdate, 12 * 60 * 60 * 1000);
    checkUpdate();
  }

  check.addEventListener("click", () => checkUpdate(true));
  byId("update-details").addEventListener("click", openUpdateSettings);
  byId("update-later").addEventListener("click", () => {
    deferred = offer.version;
    banner.hidden = true;
  });
  byId("update-skip").addEventListener("click", () => {
    ignored = offer.version;
    banner.hidden = true;
    try { localStorage.setItem(ignoredKey, ignored); }
    catch { workspaceNotice("Cette version ne sera masquée que pour cette session."); }
  });
  releases.addEventListener("click", async () => {
    try { await api.openReleases(); }
    catch (error) { showError("Ouverture de GitHub impossible. " + (error?.message || error)); }
  });
  install.addEventListener("click", () => {
    byId("update-confirm-title").textContent = "Installer la " + (offer.prerelease ? "préversion " : "version ") + offer.version + " ?";
    byId("update-warning").hidden = byId("update-buttons").hidden = false;
    byId("update-running").hidden = true;
    dialog.showModal();
  });
  dialog.addEventListener("cancel", e => { if (check.disabled) e.preventDefault(); });
  byId("update-cancel").addEventListener("click", () => dialog.close());
  byId("update-confirm-install").addEventListener("click", async () => {
    if (!dialog.open || !offer?.installable || check.disabled) return;
    setBusy(true);
    banner.hidden = true;
    // Garder la boîte modale pour éviter toute nouvelle saisie avant le redémarrage.
    byId("update-confirm-title").textContent = "Installation de Factur-X Reader " + offer.version;
    byId("update-warning").hidden = byId("update-buttons").hidden = true;
    byId("update-running").hidden = false;
    progress.removeAttribute("value");
    step.textContent = "Téléchargement…";
    try {
      captureDocumentView();
      saveWorkspace();
      await flushReviews();
      await api.installUpdate(offer.version, percent => {
        progress.value = percent;
        step.textContent = percent < 100 ? "Téléchargement " + percent + " %"
          : "Vérification de la signature et installation avant redémarrage…";
      });
    } catch (error) {
      dialog.close();
      showError(error?.message || error);
      setBusy(false);
    }
  });

  SETTING_APPLIERS.updates = scheduleChecks;
  scheduleChecks();
}
