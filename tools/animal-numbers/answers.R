# Synthetic inputs only. Run from the repository root.
source("crates/daemon/assets/quick/sample-size.R")
a <- list(unit="animal",purpose="next",spread="sd",sd="10",delta="10",loss="10",power="80",alpha="5",source="Synthetic pilot",outcome="Area, day 14 (mm²)",design="independent",fixed="12")
calc <- function(...) sandhill_size(modifyList(a,list(...)))$facts
z <- calc()
stopifnot(z$n==17,z$prepare==19,z$total==38,abs(z$power-.8057521)<1e-6,
 abs(z$enough-.4976523)<1e-6,abs(z$fixed_power-.6450221)<1e-6,abs(z$mde-12.01085)<.001,
 calc(design="before")$total==12,calc(design="pairs")$total==24,
 calc(spread="sem",sd="2",pilot_n="9")$sd==6,
 calc(spread="range",sd="8,10,12")$range=="8 → 12, 10 → 17, 12 → 24",
 calc(spread="table",pilot="a 1 2, b 3 4, c 5 6")$small,
 calc(spread="table",design="before",pilot="a 1 2,b 3 5,c 4 7")$sd==1,
 calc(design="before",delta="1",sd="10",alpha="1",power="90")$n==1492)
bad <- function(...) inherits(try(calc(...),silent=TRUE),"try-error")
stopifnot(bad(unit="well"),bad(purpose="observed"),bad(spread="sem",pilot_n=""),bad(loss="100"),
 bad(sd="0"),bad(spread="table",pilot="a 1 2,a 2 3"),bad(fixed="2.5"),bad(source=""))
stopifnot(eval(parse(text=z$code),new.env(parent=as.environment("package:stats")))$n==17)
# Property checks on synthetic data. Loss rounding must not add a unit
# when n / retention is mathematically an integer.
set.seed(1831)
for(i in 1:256) {
  k <- sample.int(500,1)+1
  sem <- runif(1,.01,100)
  loss <- sample(0:95,1)
  n <- sample.int(1000,1)
  stopifnot(abs(size_sd(as.character(sem),as.character(k))/sqrt(k)-sem)<1e-9)
  m <- size_prepare(n,loss/100)
  stopifnot(m*(100-loss)>=100*n,(m-1)*(100-loss)<100*n)
}
stopifnot(size_prepare(7,.93)==100)
# Textbook pooled reference only. Do not use it as the Welch oracle.
stopifnot(ceiling(power.t.test(delta=.5,power=.8)$n)==64,
 abs(power.t.test(delta=1,power=.8,type="paired",strict=TRUE)$n-9.93785)<.0001,
 abs(calc(fixed="16")$fixed_power-.7798272)<1e-6,
 abs(calc(design="before",delta="1",sd="10",alpha="1",power="90")$power-.9001687)<1e-6,
 calc(loss="0.0")$total==34)
for (i in 1:256) {
  x <- sample.int(99999,1)/100
  stopifnot(abs(size_number(sprintf(" %.2f ",x),"input")-x)<1e-9,
            inherits(try(size_number(paste0(x,"x"),"input"),silent=TRUE),"try-error"))
}
source("crates/daemon/assets/quick/sample-groups.R")
source("tools/animal-numbers/groups-answers.R")
source("tools/animal-numbers/event-answers.R")
source("tools/animal-numbers/visit-answers.R")
source("tools/animal-numbers/assay-answers.R")
