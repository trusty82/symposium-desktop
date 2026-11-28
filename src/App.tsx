import '@fontsource-variable/archivo/wdth.css';
import './ui/tokens.css';
import { getVersion } from '@tauri-apps/api/app';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useCallback, useEffect, useRef, useState } from 'react';
import './App.css';
import { type Activity, type AddonStatus, type Candidate, type Page, type Settings, type SyncReport } from './types';
import AddonPage from './ui/AddonPage';
import CharactersPage from './ui/CharactersPage';
import CombatPage from './ui/CombatPage';
import Home from './ui/Home';
import LinkPage from './ui/LinkPage';
import Palette, { type Command } from './ui/Palette';
import Rail from './ui/Rail';
import Onboarding from './ui/Onboarding';
import SettingsPage from './ui/SettingsPage';
import SignIn from './ui/SignIn';
import Tour, { markTour, resetTours, seenTours, type TourStep } from './ui/Tour';
import Toasts, { type Toast } from './ui/Toasts';
import { startRaidReminder } from './reminder';
import { versionLabel } from './version';

/** Tout ce dont les écrans ont besoin : état et actions. */
export interface Ctx {
    settings: Settings | null;
    addon: AddonStatus | null;
    candidates: Candidate[];
    version: string;
    autostart: boolean;
    /** Version du Microsoft Store : mises à jour par le Store, démarrage avec Windows dans ses Paramètres. */
    store: boolean;
    busy: string | null;
    activity: Activity[];
    ready: boolean;
    site: string;
    go: (page: Page) => void;
    open: (url: string) => void;
    notify: (message: string, ok?: boolean) => void;
    save: (patch: Partial<Pick<Settings, 'token' | 'savedVariables' | 'updateAddon' | 'betaAddon' | 'uploadCombatLogs'>>) => Promise<boolean>;
    detect: () => Promise<void>;
    /** Relit les réglages, l'addon et les dossiers du jeu (après une liaison faite en Rust). */
    refresh: () => Promise<void>;
    syncNow: () => Promise<void>;
    updateAddon: () => Promise<void>;
    checkUpdate: () => Promise<void>;
    toggleAutostart: () => Promise<void>;
    refreshStandings: () => Promise<void>;
    /** Relance les visites guidées (réglages). */
    replayTours: () => void;
    /** Déconnecte l'application de ce compte : retour à l'écran de connexion, puis au premier lancement. */
    signOut: () => Promise<void>;
}

const ONBOARDED = 'symposium.onboarded';
// Premier lancement de l'application 2.0 : un membre déjà installé passe l'onboarding, une seule fois.
const MIGRATED = 'symposium.v2';

/** La visite de l'accueil, au premier passage (puis depuis les réglages). */
const HOME_TOUR: TourStep[] = [
    { target: 'rail', title: 'Le menu', text: 'L’état, tes personnages, tes comptes, l’addon, les combats envoyés et les réglages.' },
    { target: 'etat', title: 'L’état', text: 'Ce que fait l’application en ce moment, et l’action utile s’il y en a une.' },
    { target: 'tuiles', title: 'Fiche, combats, addon', text: 'Le dernier envoi de ta fiche, de tes combats de boss, et la version de l’addon.' },
    { target: 'chronique', title: 'L’activité', text: 'Tout ce que l’application a envoyé ou mis à jour, le plus récent en haut.' },
];

function readFlag(key: string): boolean {
    try {
        return localStorage.getItem(key) === '1';
    } catch {
        return false;
    }
}

function writeFlag(key: string) {
    try {
        localStorage.setItem(key, '1');
    } catch {
        // Stockage indisponible : l'onboarding reviendra au prochain lancement.
    }
}

const fromReport = (kind: Activity['kind'], r: SyncReport): Activity => ({
    id: `${kind}-${r.at}-${r.message}`,
    at: r.at,
    kind,
    ok: r.ok,
    message: r.message,
    url: r.url,
});

export default function App() {
    const [page, setPage] = useState<Page>('home');
    const [settings, setSettings] = useState<Settings | null>(null);
    const [addon, setAddon] = useState<AddonStatus | null>(null);
    const [candidates, setCandidates] = useState<Candidate[]>([]);
    const [version, setVersion] = useState('');
    const [autostart, setAutostart] = useState(false);
    const [store, setStore] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [activity, setActivity] = useState<Activity[]>([]);
    const [toasts, setToasts] = useState<Toast[]>([]);
    const [palette, setPalette] = useState(false);
    const [onboarded, setOnboarded] = useState(() => readFlag(ONBOARDED));
    const [tour, setTour] = useState<TourStep[] | null>(null);
    // La page d'accueil (connexion) à chaque ouverture : on entre avec « Continuer » ou après la connexion.
    const [entered, setEntered] = useState(false);

    const push = useCallback((item: Activity) => {
        setActivity((list) => (list.some((a) => a.id === item.id) ? list : [item, ...list].sort((a, b) => b.at - a.at).slice(0, 30)));
    }, []);

    const notify = useCallback((message: string, ok = true) => {
        const id = Date.now() + Math.random();
        setToasts((list) => [...list, { id, message, ok }]);
        setTimeout(() => setToasts((list) => list.filter((t) => t.id !== id)), 4500);
    }, []);

    const refreshAddon = useCallback(() => {
        invoke<AddonStatus>('addon_status').then(setAddon).catch(() => {});
    }, []);

    useEffect(() => {
        invoke<Settings>('get_settings').then((s) => {
            setSettings(s);
            if (s.lastSync) push(fromReport('fiche', s.lastSync));
            if (s.lastCombat) push(fromReport('combat', s.lastCombat));
        });
        invoke<Candidate[]>('detect_saved_variables').then(setCandidates);
        isEnabled().then(setAutostart).catch(() => {});
        invoke<boolean>('store_build').then(setStore).catch(() => {});
        getVersion().then(setVersion);
        refreshAddon();
        // Envois faits en arrière-plan (fin de partie, fin de combat de boss).
        const offSync = listen<SyncReport>('sync', (e) => {
            setSettings((s) => (s ? { ...s, lastSync: e.payload } : s));
            push(fromReport('fiche', e.payload));
        });
        const offCombat = listen<SyncReport>('combat', (e) => {
            setSettings((s) => (s ? { ...s, lastCombat: e.payload } : s));
            push(fromReport('combat', e.payload));
        });
        // Addon vérifié en arrière-plan (toutes les 10 minutes) : installé tout seul, ou à proposer.
        const offAddon = listen<string>('addon', (e) => {
            const message = `Addon mis à jour en ${e.payload} : fais /reload en jeu.`;
            push({ id: `addon-${e.payload}`, at: Date.now() / 1000, kind: 'addon', ok: true, message });
            refreshAddon();
        });
        const offAddonCheck = listen('addon-check', () => refreshAddon());
        // En revenant sur la fenêtre, l'état de l'addon est relu (au plus une fois par minute).
        let lastFocus = 0;
        const onFocus = () => {
            if (Date.now() - lastFocus < 60_000) return;
            lastFocus = Date.now();
            refreshAddon();
        };
        window.addEventListener('focus', onFocus);
        // L'application a suivi une autre version du jeu (Bêta, Stress Test…).
        const offSettings = listen('settings', () => {
            invoke<Settings>('get_settings').then(setSettings);
            refreshAddon();
        });
        return () => {
            offSync.then((stop) => stop());
            offCombat.then((stop) => stop());
            offSettings.then((stop) => stop());
            offAddon.then((stop) => stop());
            offAddonCheck.then((stop) => stop());
            window.removeEventListener('focus', onFocus);
        };
    }, [push, refreshAddon]);

    // ⌘K / Ctrl+K : palette de commandes.
    useEffect(() => {
        const onKey = (e: KeyboardEvent) => {
            if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
                e.preventDefault();
                setPalette((v) => !v);
            }
        };
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
    }, []);

    const hadToken = useRef<boolean | null>(null);
    useEffect(() => {
        if (settings === null) return;
        const has = Boolean(settings.token);
        if (hadToken.current === false && has) setEntered(true);
        if (!has) setEntered(false);
        hadToken.current = has;
    }, [settings]);

    useEffect(() => {
        if (!settings?.token) return;
        if (!onboarded && settings.savedVariables && !readFlag(MIGRATED)) {
            writeFlag(ONBOARDED);
            setOnboarded(true);
        }
        writeFlag(MIGRATED);
    }, [settings?.token, settings?.savedVariables, onboarded]);

    useEffect(() => {
        if (entered && onboarded && settings?.token && page === 'home' && !seenTours().includes('home')) {
            const t = window.setTimeout(() => setTour((current) => current ?? HOME_TOUR), 600);
            return () => window.clearTimeout(t);
        }
    }, [entered, onboarded, settings?.token, page]);

    // Rappel de raid (15 min avant un évènement où l'on est inscrit), tant que l'application tourne.
    const tokenRef = useRef('');
    tokenRef.current = settings?.token ?? '';
    useEffect(() => startRaidReminder(() => tokenRef.current), []);

    const site = settings?.siteUrl ?? 'https://symposium-gaming.com';
    const ready = Boolean(settings?.token && settings?.savedVariables);

    const ctx: Ctx = {
        settings,
        addon,
        candidates,
        version,
        autostart,
        store,
        busy,
        activity,
        ready,
        site,
        go: setPage,
        open: (url) => void openUrl(url),
        notify,
        save: async (patch) => {
            if (!settings) return false;
            try {
                const next = await invoke<Settings>('save_settings', {
                    token: patch.token ?? settings.token,
                    savedVariables: patch.savedVariables ?? settings.savedVariables,
                    updateAddon: patch.updateAddon,
                    betaAddon: patch.betaAddon,
                    uploadCombatLogs: patch.uploadCombatLogs,
                });
                setSettings(next);
                refreshAddon();
                return true;
            } catch (e) {
                notify(String(e), false);
                return false;
            }
        },
        detect: async () => setCandidates(await invoke<Candidate[]>('detect_saved_variables')),
        refresh: async () => {
            setSettings(await invoke<Settings>('get_settings'));
            setCandidates(await invoke<Candidate[]>('detect_saved_variables'));
            refreshAddon();
        },
        syncNow: async () => {
            setBusy('Envoi de ta fiche…');
            try {
                const report = await invoke<SyncReport | null>('sync_now');
                if (report) {
                    setSettings((s) => (s ? { ...s, lastSync: report } : s));
                    push(fromReport('fiche', report));
                    notify(report.message, report.ok);
                }
            } finally {
                setBusy(null);
            }
        },
        updateAddon: async () => {
            setBusy('Mise à jour de l’addon…');
            try {
                const installed = await invoke<string | null>('update_addon_now');
                const message = installed ? `Addon mis à jour en ${versionLabel(installed)} : fais /reload en jeu.` : 'L’addon est déjà à jour.';
                notify(message);
                if (installed) push({ id: `addon-${installed}`, at: Date.now() / 1000, kind: 'addon', ok: true, message });
                refreshAddon();
            } catch (e) {
                notify(String(e), false);
            } finally {
                setBusy(null);
            }
        },
        checkUpdate: async () => {
            setBusy('Recherche d’une mise à jour…');
            try {
                // Une mise à jour trouvée s'installe et relance l'application.
                const found = await invoke<string | null>('check_update');
                notify(found ? `Installation de la version ${found}…` : `Symposium ${version} est à jour.`);
            } catch (e) {
                notify(String(e), false);
            } finally {
                setBusy(null);
            }
        },
        refreshStandings: async () => {
            setBusy('Récupération du classement EPGP…');
            try {
                const message = await invoke<string>('refresh_standings');
                notify(message);
                push({ id: `epgp-${Date.now()}`, at: Date.now() / 1000, kind: 'addon', ok: true, message });
            } catch (e) {
                notify(String(e), false);
            } finally {
                setBusy(null);
            }
        },
        signOut: async () => {
            if (await ctx.save({ token: '' })) {
                try {
                    localStorage.removeItem(ONBOARDED);
                } catch {
                    // sans gravité
                }
                setOnboarded(false);
                resetTours();
                notify('Déconnecté : l’application n’a plus accès à ton compte.');
            }
        },
        replayTours: () => {
            resetTours();
            setPage('home');
            setTour(HOME_TOUR);
        },
        toggleAutostart: async () => {
            if (autostart) await disable();
            else await enable();
            setAutostart(await isEnabled());
        },
    };

    const commands: Command[] = [
        { id: 'sync', label: 'Envoyer ma fiche maintenant', icon: 'send', run: ctx.syncNow, disabled: !ready },
        { id: 'addon', label: 'Mettre à jour l’addon', icon: 'addon', run: ctx.updateAddon, disabled: !addon?.updateAvailable },
        { id: 'epgp', label: 'Récupérer le classement EPGP maintenant', icon: 'refresh', run: ctx.refreshStandings, disabled: !ready },
        ...(store ? [] : [{ id: 'update', label: 'Rechercher une mise à jour de Symposium', icon: 'refresh', run: ctx.checkUpdate } as Command]),
        { id: 'site', label: 'Ouvrir le site de la guilde', icon: 'external', run: () => ctx.open(site) },
        { id: 'profil', label: 'Ouvrir mon profil sur le site', icon: 'external', run: () => ctx.open(`${site}/profil`) },
        { id: 'calendar', label: 'Ouvrir le calendrier des sorties', icon: 'external', run: () => ctx.open(`${site}/calendrier`) },
        { id: 'go-home', label: 'Aller à l’accueil', icon: 'home', run: () => setPage('home') },
        { id: 'go-characters', label: 'Mes personnages (choisir mon préféré)', icon: 'people', run: () => setPage('characters') },
        { id: 'go-link', label: 'Aller à la liaison (jeton, fichier)', icon: 'link', run: () => setPage('link') },
        { id: 'go-addon', label: 'Aller à l’addon', icon: 'addon', run: () => setPage('addon') },
        { id: 'go-combat', label: 'Aller aux combats', icon: 'combat', run: () => setPage('combat') },
        { id: 'go-settings', label: 'Aller aux réglages', icon: 'settings', run: () => setPage('settings') },
    ];

    const finishOnboarding = (withTour: boolean) => {
        writeFlag(ONBOARDED);
        setOnboarded(true);
        setPage('home');
        if (withTour) setTour(HOME_TOUR);
        else markTour('home');
    };

    if (!settings) return <div className="loading" aria-busy="true" />;
    if (!settings.token || !entered) {
        return (
            <>
                <SignIn ctx={ctx} onContinue={() => setEntered(true)} />
                <Toasts toasts={toasts} />
            </>
        );
    }
    if (!onboarded) {
        return (
            <>
                <Onboarding ctx={ctx} onDone={finishOnboarding} />
                <Toasts toasts={toasts} />
            </>
        );
    }

    return (
        <div className="shell">
            <Rail page={page} go={setPage} ready={ready} addonAlert={Boolean(addon?.updateAvailable)} onPalette={() => setPalette(true)} />
            <main className="stage" key={page}>
                {page === 'home' && <Home ctx={ctx} />}
                {page === 'characters' && <CharactersPage ctx={ctx} />}
                {page === 'link' && <LinkPage ctx={ctx} />}
                {page === 'addon' && <AddonPage ctx={ctx} />}
                {page === 'combat' && <CombatPage ctx={ctx} />}
                {page === 'settings' && <SettingsPage ctx={ctx} />}
            </main>
            {palette && <Palette commands={commands} onClose={() => setPalette(false)} />}
            <Toasts toasts={toasts} />
            {tour && (
                <Tour
                    steps={tour}
                    onClose={() => {
                        markTour('home');
                        setTour(null);
                    }}
                />
            )}
        </div>
    );
}
