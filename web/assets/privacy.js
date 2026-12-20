// Shows the privacy page in the visitor's language, or in English when it has no article in it.
import { language } from './i18n.js';

const articles = [...document.querySelectorAll('article[data-language]')];
const shown = articles.some((article) => article.dataset.language === language) ? language : 'en';
for (const article of articles) article.hidden = article.dataset.language !== shown;
document.documentElement.lang = shown;
