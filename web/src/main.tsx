// Strata Multiview : les écrans et leur éditeur, et la page du tally (un onglet des réglages du Core).
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import '@strata/ui/styles.css';
import './mv.css';
import { ContextMenuHost, DialogHost, Toasts, installEscape, installTooltips, setLang } from '@strata/ui';
import { App } from './App';
import { Tally } from './Tally';

setLang('fr');
installTooltips();
installEscape();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    {location.pathname === '/tally' ? <Tally /> : <App />}
    <Toasts />
    <DialogHost />
    <ContextMenuHost />
  </StrictMode>,
);
