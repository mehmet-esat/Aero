// The language of a page: two letters, or nothing if it cannot be told. Many pages do
// not say it, or say "en" out of habit, so the words have a say too.
(()=>{const l=(document.documentElement.lang||'').slice(0,2).toLowerCase();
const t=(document.body?.innerText||'').slice(0,6000).toLowerCase(),n=r=>(t.match(r)||[]).length;
const tr=n(/(?<=\s)(ve|bir|bu|için|ile|da|de|çok|daha|olarak)(?=\s)/g),en=n(/(?<=\s)(the|and|of|to|in|is|for|with|that)(?=\s)/g);
if(tr>5&&tr>en*2)return'tr';if(en>5&&en>tr*2)return'en';return l})()
