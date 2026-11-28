import { invoke } from '@tauri-apps/api/core';
import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification';

interface NextEvent {
    id: string;
    title: string;
    /** Secondes depuis 1970. */
    start: number;
    status: 'in' | 'bench';
    role: string | null;
}

const ON = 'symposium.raidReminder';
const DONE = 'symposium.raidReminded';
const BEFORE = 15 * 60;

export function reminderOn(): boolean {
    try {
        return localStorage.getItem(ON) !== '0';
    } catch {
        return true;
    }
}

export function setReminder(on: boolean) {
    try {
        localStorage.setItem(ON, on ? '1' : '0');
    } catch {
        // Stockage indisponible : le rappel reste actif.
    }
}

function reminded(): string[] {
    try {
        return JSON.parse(localStorage.getItem(DONE) ?? '[]');
    } catch {
        return [];
    }
}

/**
 * Rappel de raid : 15 minutes avant un évènement où l'on est inscrit (équipe ou banc), une
 * notification du système, une seule fois. Le site donne le prochain évènement (/me, site v2) ;
 * relu toutes les 5 minutes, la notification part à l'heure dite.
 */
export function startRaidReminder(token: () => string): () => void {
    let timer: number | null = null;

    const check = async () => {
        if (!reminderOn() || !token()) return;
        let next: NextEvent | null = null;
        try {
            const me = await invoke<{ nextEvent?: NextEvent | null }>('test_connection', { token: token() });
            next = me.nextEvent ?? null;
        } catch {
            return;
        }
        if (timer) window.clearTimeout(timer);
        if (!next || reminded().includes(next.id)) return;
        const wait = (next.start - BEFORE) * 1000 - Date.now();
        if (wait > 6 * 60 * 1000 || next.start * 1000 < Date.now()) return;
        const event = next;
        timer = window.setTimeout(() => void notify(event), Math.max(0, wait));
    };

    const notify = async (event: NextEvent) => {
        if (!reminderOn() || reminded().includes(event.id)) return;
        let granted = await isPermissionGranted();
        if (!granted) granted = (await requestPermission()) === 'granted';
        if (!granted) return;
        const minutes = Math.max(1, Math.round((event.start * 1000 - Date.now()) / 60000));
        sendNotification({
            title: `${event.title} dans ${minutes} min`,
            body: event.status === 'in' ? `Tu es inscrit${event.role ? ` en ${event.role}` : ''}. À tout de suite en jeu !` : 'Tu es remplaçant : reste disponible.',
        });
        try {
            localStorage.setItem(DONE, JSON.stringify([...reminded(), event.id].slice(-30)));
        } catch {
            // sans gravité
        }
    };

    void check();
    const every = window.setInterval(() => void check(), 5 * 60 * 1000);
    return () => {
        window.clearInterval(every);
        if (timer) window.clearTimeout(timer);
    };
}
