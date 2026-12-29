"""The second set: other layouts, fonts and equations. Written before the finder was mended, and
run once after the code was frozen. All text and equations are made up."""

from make import Text, eq, rows
from set1 import FIGURE, flow

NARROW = r"\setlength{\textwidth}{6.9in}\setlength{\oddsidemargin}{-0.2in}\setlength{\topmargin}{-0.6in}\setlength{\textheight}{9.4in}"

WIDE_TABLE = r"""
\begin{table}[%s]\centering
\begin{tabular}{|l|c|c|}\hline
Quantity & Symbol & Relation \\ \hline
Speed & $v$ & $v=s/t$ \\ \hline
Force & $F$ & $F=ma$ \\ \hline
Work & $W$ & $W\le Fs$ \\ \hline
\end{tabular}
\caption{Quantities and how they are related.}\end{table}
"""

LIST = r"""
\begin{itemize}
\item $\alpha=0.3$ for the first run, and $\beta=2$;
\item $n\ge 40$ in every group, as before;
\item no value is given for $\kappa$.
\end{itemize}
"""

DOCUMENTS = [
    {
        "name": "b-flush-left",
        "options": "11pt,fleqn",
        "preamble": r"\usepackage{helvet}\renewcommand{\familydefault}{\sfdefault}\setlength{\mathindent}{24pt}",
        "blocks": flow(
            101,
            r"\section{Heat in a rod}",
            eq(r"\rho c_{p}\frac{\partial T}{\partial t}=\nabla\cdot(\lambda\nabla T)+\dot{q}", "2.1"),
            eq(r"T(x,0)=T_{0}", "2.2", "short"),
            eq(r"\mathrm{Bi}=\frac{h L}{\lambda}", None, "plain"),
            LIST,
            eq(r"T(x,t)=T_{\infty}+\sum_{n=1}^{\infty}C_{n}\cos(\mu_{n}x)\,e^{-\mu_{n}^{2}at}", "2.3", "tall"),
            rows("align", [((r"C_{n}", r"=\frac{4\sin\mu_{n}}{2\mu_{n}+\sin 2\mu_{n}},"), "2.4"), ((r"\mu_{n}\tan\mu_{n}", r"=\mathrm{Bi}."), "2.5")]),
            eq(r"q\propto\Delta T^{5/4}", None, "plain", "short"),
            words=3,
        ),
    },
    {
        "name": "b-narrow-columns",
        "options": "10pt,twocolumn",
        "preamble": r"\usepackage{palatino}\setlength{\columnsep}{14pt}" + NARROW,
        "blocks": flow(
            102,
            r"\section{Choice of a portfolio}",
            eq(r"\max_{w}\;w^{\top}\mu-\frac{\gamma}{2}w^{\top}\Sigma w\quad\text{subject to}\quad w^{\top}\mathbf{1}=1", "1", "wide"),
            eq(r"w^{*}=\frac{1}{\gamma}\Sigma^{-1}(\mu-\nu\mathbf{1})", "2"),
            eq(r"\operatorname{Var}(R_{p})=\sum_{i}\sum_{j}w_{i}w_{j}\sigma_{ij}", "3", "tall"),
            rows("align", [((r"S(w)", r"=\frac{w^{\top}\mu-r_{f}}{\sqrt{w^{\top}\Sigma w}}"), None), ((r"", r"\le\sqrt{(\mu-r_{f}\mathbf{1})^{\top}\Sigma^{-1}(\mu-r_{f}\mathbf{1})},"), "4"), ((r"\beta_{i}", r"=\frac{\sigma_{im}}{\sigma_{m}^{2}}."), "5")], "wide"),
            eq(r"C_{t}=S_{t}N(d_{1})-Ke^{-r\tau}N(d_{2})", "6"),
            eq(r"d_{1,2}=\frac{\ln(S_{t}/K)+(r\pm\sigma^{2}/2)\tau}{\sigma\sqrt{\tau}}", None, "plain"),
            WIDE_TABLE % "t",
            eq(r"dS_{t}=\mu S_{t}\,dt+\sigma S_{t}\,dW_{t}", "7", "short"),
            rows("gather*", [(r"U'(c)>0,\qquad U''(c)<0,", None), (r"\lim_{c\to 0}U'(c)=\infty.", None)], "plain"),
            eq(r"\Lambda=\begin{bmatrix}\lambda_{1}&&\\&\ddots&\\&&\lambda_{k}\end{bmatrix}", "8", "matrix"),
        ),
    },
    {
        "name": "b-large-type",
        "options": "12pt",
        "preamble": r"\usepackage{times}\linespread{1.4}",
        "blocks": flow(
            103,
            r"\section{Quanta}",
            eq(r"i\hbar\frac{\partial}{\partial t}\Psi(\mathbf{r},t)=\hat{H}\Psi(\mathbf{r},t)", "10"),
            eq(r"[\hat{x},\hat{p}]=i\hbar", "11", "short"),
            eq(r"\langle\hat{A}\rangle=\int\psi^{*}\hat{A}\psi\,d^{3}r", None, "plain", "tall"),
            eq(r"E_{n}=\hbar\omega\left(n+\frac{1}{2}\right),\quad n=0,1,2,\dots", "12"),
            eq(r"\psi_{0}(x)=\left(\frac{m\omega}{\pi\hbar}\right)^{1/4}\exp\left(-\frac{m\omega x^{2}}{2\hbar}\right)", "13", "wide"),
            eq(r"P=\begin{cases}1-e^{-2\kappa a}&\text{if }E>V_{0},\\ e^{-2\kappa a}&\text{otherwise}\end{cases}", "14", "cases"),
            words=3,
        ),
    },
    {
        "name": "b-extended",
        "options": "11pt",
        "preamble": r"\usepackage{bookman}\setlength{\parindent}{0pt}\setlength{\parskip}{8pt}",
        "blocks": flow(
            104,
            r"\section*{Extra derivations}",
            eq(r"\mathcal{F}[q]=\mathbb{E}_{q}[\log q(z)-\log p(x,z)]", "S.1"),
            eq(r"\log p(x)=\mathrm{KL}(q\,\|\,p)-\mathcal{F}[q]", "S.2"),
            rows("align", [((r"\frac{\partial\mathcal{F}}{\partial m}", r"=m-\frac{1}{s}\sum_{i}x_{i},"), "S.3a"), ((r"\frac{\partial\mathcal{F}}{\partial s}", r"=\frac{1}{2s^{2}}-\frac{1}{2}."), "S.3b")]),
            eq(r"z=\mu+\sigma\odot\epsilon", "S.4", "short"),
            eq(r"\nabla_{\phi}\mathcal{F}\simeq\frac{1}{K}\sum_{k=1}^{K}\nabla_{\phi}\log q_{\phi}(z_{k})\,\bigl(\ell_{k}-b\bigr)", "S.5", "tall"),
        ),
    },
    {
        "name": "b-left-columns",
        "options": "10pt,twocolumn,leqno",
        "preamble": r"\usepackage{times}",
        "blocks": flow(
            105,
            r"\section{Graphs}",
            eq(r"\sum_{v\in V}\deg(v)=2|E|", "1", "tall"),
            eq(r"|V|-|E|+|F|=2", "2", "short"),
            eq(r"L=D-A", "3", "short"),
            eq(r"h(G)=\min_{0<|S|\le n/2}\frac{|\partial S|}{|S|}", "4"),
            rows("align", [((r"\lambda_{2}", r"\le 2h(G),"), "5"), ((r"\lambda_{2}", r"\ge\frac{h(G)^{2}}{2\Delta}."), "6")]),
            FIGURE % "t",
            eq(r"\chi(G)\le\Delta(G)+1", None, "plain", "short"),
            eq(r"A_{ij}=\begin{cases}1,&\{i,j\}\in E,\\0,&\text{else}\end{cases}", "7", "cases"),
            rows("multline", [(r"\Pr[X\ge(1+\delta)\mu]", None), (r"\le\exp\left(-\frac{\delta^{2}\mu}{2+\delta}\right)", "8")]),
        ),
    },
    {
        "name": "b-dense",
        "options": "10pt",
        "blocks": [
            *flow(106, r"\section{Many steps}", words=5),
            eq(r"a^{2}+b^{2}=c^{2}", "21", "close", "short"),
            "gives",
            eq(r"\frac{a}{c}=\cos\theta,\quad\frac{b}{c}=\sin\theta", None, "plain", "close"),
            "hence",
            eq(r"\cos^{2}\theta+\sin^{2}\theta=1", "22", "close"),
            "and, by the same steps,",
            eq(r"1+\tan^{2}\theta=\frac{1}{\cos^{2}\theta}.", "23", "close"),
            *flow(107, rows("align", [((r"\sin 2\theta", r"=2\sin\theta\cos\theta,"), "24"), ((r"\cos 2\theta", r"=\cos^{2}\theta-\sin^{2}\theta"), None), ((r"", r"=1-2\sin^{2}\theta,"), "25"), ((r"\tan 2\theta", r"=\frac{2\tan\theta}{1-\tan^{2}\theta}."), "26")])),
            *flow(108, eq(r"e^{i\theta}=\cos\theta+i\sin\theta", "27"), eq(r"\oint_{C}\frac{f(z)}{z-a}\,dz=2\pi i f(a)", None, "plain", "tall")),
            eq(r"\prod_{k=1}^{n-1}\sin\frac{k\pi}{n}=\frac{n}{2^{n-1}}", "28", "tall"),
            Text(109)(5),
        ],
    },
    {
        "name": "b-over-columns",
        "options": "11pt,twocolumn",
        "preamble": r"\allowdisplaybreaks\setlength{\textheight}{6in}\usepackage{lmodern}\usepackage[T1]{fontenc}",
        "blocks": flow(
            110,
            r"\section{Recurrences}",
            rows("align", [((r"T(n)", r"=2T(n/2)+n"), None), ((r"", r"=4T(n/4)+2n"), None), ((r"", r"=8T(n/8)+3n"), None), ((r"", r"=\dots=n\log_{2}n+n."), "1")], "split"),
            rows("align", [((r"F_{%d}" % k, r"=F_{%d}+F_{%d}," % (k - 1, k - 2)), str(k)) for k in range(2, 12)], "split"),
            eq(r"F_{n}=\frac{\varphi^{n}-(-\varphi)^{-n}}{\sqrt{5}}", "12"),
            eq(r"\varphi=\frac{1+\sqrt{5}}{2}\approx 1.618", None, "plain"),
            eq(r"\sum_{k=0}^{n}F_{k}=F_{n+2}-1", "13", "tall"),
            words=5,
        ),
    },
    {
        "name": "b-sans",
        "options": "11pt",
        "engine": "xelatex",
        "preamble": r"\usepackage{fontspec}\setmainfont{Times New Roman}\setsansfont{lmsans10-regular.otf}\renewcommand{\familydefault}{\sfdefault}",
        "blocks": flow(
            111,
            r"\appendix\section{Signals}",
            eq(r"X_{k}=\sum_{n=0}^{N-1}x_{n}e^{-2\pi i kn/N}", "A1", "tall"),
            eq(r"x_{n}=\frac{1}{N}\sum_{k=0}^{N-1}X_{k}e^{2\pi i kn/N}", "A2", "tall"),
            eq(r"(f*g)(t)=\int_{-\infty}^{\infty}f(\tau)g(t-\tau)\,d\tau", "A3", "tall"),
            eq(r"H(s)=\frac{\omega_{c}}{s+\omega_{c}}", "A4"),
            eq(r"f_{s}>2f_{\max}", None, "plain", "short"),
            eq(r"\mathrm{SNR}=10\log_{10}\frac{P_{s}}{P_{n}}\;\mathrm{dB}", "A5"),
        ),
    },
]
