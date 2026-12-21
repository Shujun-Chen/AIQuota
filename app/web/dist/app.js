var G=document.getElementById("app"),X=!1,J={refreshing:!1,lastError:"",hasData:!1,fetchedAt:""},H="#04B54B",N="#F5A623",P="#F73646";function B(j){return String(j??"").replace(/[&<>"']/g,(z)=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"})[z])}function q(j){if(j>=60)return H;if(j>=25)return N;return P}function y(j){if(j===Math.round(j))return`${Math.round(j)}%`;return`${j.toFixed(1)}%`}function S(j){return`${String(j.getHours()).padStart(2,"0")}:${String(j.getMinutes()).padStart(2,"0")}`}function U(){if(J.refreshing&&!J.hasData)return"正在连接各服务…";if(!J.fetchedAt)return"尚未刷新";let j=new Date(J.fetchedAt);if(Number.isNaN(j.getTime()))return"尚未刷新";return`更新于 ${S(j)}`}function Y(j){let z=Math.max(0,Math.min(100,j.remaining)),K=!!j.displayText,V=K?j.displayText:y(j.remaining);return`
    <div class="win">
      <div class="meta">
        <span class="lbl">${B(j.label)}</span>
        <span><span class="pct">${B(V)}</span> <span class="lbl">${B(j.resetText)}</span></span>
      </div>
      ${K?"":`<div class="bar"><i style="width:${z}%;background:${q(j.remaining)}"></i></div>`}
    </div>`}function L(j){let z=(j.windows||[]).map(Y).join(""),K=(j.detailLines||[]).map((C)=>`<div class="detail">${B(C)}</div>`).join(""),V=j.error?`<div class="err">${B(j.error)}</div>`:"",$=j.amountText?`<div class="amount">${B(j.amountText)}</div>`:"";return`
    <section class="card">
      <div class="row">
        <span class="name">${B(j.name)}</span>
        ${j.remaining!==null&&j.remaining!==void 0?`<span class="pct" style="color:${q(j.remaining)}">${y(j.remaining)}</span>`:""}
      </div>
      ${$}
      ${j.subtitle?`<div class="sub">${B(j.subtitle)}</div>`:""}
      ${z}
      ${K}
      ${V}
    </section>`}function Z(j){let z=j?.providers||[],K=z.map((C)=>C.remaining).filter((C)=>C!==null&&C!==void 0),V="";if(K.length){let C=Math.min(...K);V=`
      <section class="card">
        <div class="overall">
          <span class="num" style="color:${q(C)}">${y(C)}</span>
          <div class="rest">
            <div class="name">整体余量</div>
            <div class="sub">取各家最低额度窗口</div>
          </div>
        </div>
      </section>`}let $=J.lastError?`<div class="banner">刷新失败：${B(J.lastError)}（显示上次结果）</div>`:"";G.innerHTML=`
    <header>
      <h1>AIQuota</h1>
      <span class="headline">${B(U())}</span>
      <button id="refresh" ${X?"disabled":""}>${X?"刷新中…":"刷新"}</button>
      <button id="quit">退出</button>
    </header>
    ${$}
    ${V}
    ${z.map(L).join("")}
    ${z.length===0?'<p class="loading">正在连接各服务…</p>':""}
  `,document.getElementById("refresh")?.addEventListener("click",()=>void O()),document.getElementById("quit")?.addEventListener("click",()=>void W())}async function _(){try{let j=await fetch("/api/quota",{cache:"no-store"});if(!j.ok)return null;return await j.json()}catch{return null}}async function k(){try{let j=await fetch("/api/meta",{cache:"no-store"});if(j.ok)J=await j.json()}catch{}}async function O(){X=!0,Z(await _());try{await fetch("/api/refresh",{method:"POST"})}catch{}await D()}async function D(){for(let j=0;j<120;j++)if(await new Promise((z)=>window.setTimeout(z,1000)),await k(),!J.refreshing)break;X=!1,Z(await _())}async function W(){try{await fetch("/api/quit",{method:"POST"})}catch{}}async function b(){await k(),X=J.refreshing,Z(await _()),fetch("/api/refresh",{method:"POST"}).catch(()=>{return}),await D(),window.setInterval(async()=>{if(document.hidden)return;await k(),Z(await _())},60000)}b();
