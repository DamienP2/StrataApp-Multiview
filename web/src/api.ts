// Le client de l'API de Multiview : JSON, erreurs en français. Le Core relaie Multiview et ajoute
// l'identité ; une session expirée (401) renvoie à la connexion du Core.
import { toast } from '@strata/ui';

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  let res: Response;
  try {
    res = await fetch(path, { method, credentials: 'same-origin', headers: body === undefined ? {} : { 'Content-Type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
  } catch {
    throw new Error('the server does not answer');
  }
  if (res.status === 401) location.reload();
  const text = await res.text();
  if (!res.ok) throw new Error(text || res.statusText);
  return (text ? JSON.parse(text) : undefined) as T;
}

const FR: Record<string, string> = {
  'the server does not answer': 'Le serveur ne répond pas',
  'you are not allowed to do this': 'Pas permis',
  'only the server administrators': 'Réservé aux administrateurs',
  'give a name': 'Donner un nom',
  'this name is already taken': 'Ce nom est déjà pris',
  '16 screens at most': '16 écrans au plus',
  '50 memories at most': '50 mémoires au plus',
  '80 items at most': '80 éléments au plus',
  'this format does not exist': 'Format inconnu',
  'this item is not valid': 'Élément non valide',
  'this time is not valid': 'Heure ou durée à revoir',
  'this source does not exist': 'Source retirée du Routage',
  'this screen no longer exists': 'Écran supprimé',
  'this screen has changed': 'L’écran a changé',
  'this memory no longer exists': 'Mémoire supprimée',
  'this image cannot be read': 'Image illisible',
  'give a port from 1024 to 65535': 'Port de 1024 à 65535',
  'this port is already used': 'Port déjà pris',
  'this mixer no longer exists': 'Mélangeur supprimé',
  'the settings cannot be written': 'Réglages non enregistrés : disque plein ?',
};

export const said = (m: string) => FR[m] ?? m;

export const report = (e: unknown) => toast(said((e as Error)?.message ?? String(e)), 'error');

/** Un appel dont l'erreur est dite ; faux : refusé. */
export const call = (method: string, path: string, body?: unknown) =>
  api(method, path, body).then(
    () => true,
    (e) => (report(e), false),
  );
