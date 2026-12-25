# Fixed before implementation. Synthetic unless a printed reference is named.
source("crates/daemon/assets/quick/sample-size.R")
source("crates/daemon/assets/quick/sample-events.R")
b <- list(design="binary",purpose="next",unit="animal",outcome="Event",origin="Entry",
          cause="death",days="30",rates="20,80",source="Synthetic",loss="10",
          alpha="5",power="80",fixed="14",step="1",hazards="constant")
events <- function(...) size_events(modifyList(b,list(...)))$facts
invalid <- function(...) inherits(try(events(...),silent=TRUE),"try-error")
z <- events()
p <- vapply(z$curve,function(point) point$p,0)
stopifnot(z$n==12,z$total==28,abs(z$fixed_power-.8374045)<1e-6,
          max(abs(p[9:13]-c(.6353228,.7343029,.8115276,.8688275,.8374045)))<1e-6,
          events(power="85")$n==13,grepl("14",z$dip),eval(parse(text=z$code))$n==12,
          invalid(cause="competing"),invalid(cause=""),invalid(unit="well"),
          invalid(design="time",hazards="cross"),invalid(design="time",rates="90,100"),
          invalid(rates="10,10"),invalid(rates="1,2,"),invalid(days="2.5"),invalid(loss="100"))
# Stata 15 power logrank, p. 18. Only the event approximation is printed.
ref <- event_seed(c(.7,.7^.57),.05,.90,0,1)
stopifnot(abs(ref$events-133.015)<.001,ref$initial==275,ceiling(ref$events)==134,
          abs(ref$q-.2420)<.0001,event_seed(c(.7,.7^.57),.05,.90,.1,1)$q<ref$q)
# Compare the batched test with the analysis on the same tied observations.
source("crates/daemon/assets/quick/stats.R")
g <- rep(1:2,each=4)
sm <- sandhill_survival$sums(c(1,1,2,2,1,2,2,2),c(TRUE,TRUE,FALSE,TRUE,FALSE,TRUE,FALSE,FALSE),g,1:2)
stopifnot(abs(event_rank(matrix(c(2,1,0,1)),matrix(c(0,1,1,2)),4)-
              sandhill_survival$chi_of(sm)["p"])<1e-10,
          is.na(event_rank(matrix(c(0,4)),matrix(c(0,4)),4)))
set.seed(1845)
seed <- .Random.seed
s <- events(design="time",rates="40,75")
stopifnot(s$n==31,s$total==62,abs(s$power-.8041)<.015,
          identical(eval(parse(text=s$code))$power,s$power),identical(seed,.Random.seed))
stopifnot(events(rates="20,80,40")$n>=12,
          events(design="time",rates="40,75,65",days="20,30",step="5")$n>31)
for(i in seq_len(as.integer(Sys.getenv("EVENT_CASES","256")))) {
  r <- runif(3,.01,.99)
  loss <- runif(1,0,.9)
  follow <- sample(1:10,3)/10
  bins <- event_bins(r[1],loss,10,follow)
  p <- sample(c(.001,.015,.02,.04,.06,.5),3,replace=TRUE)
  stopifnot(abs(sum(bins)-1)<1e-12,min(bins)> -1e-15,
            event_holm(p[1],p[2],p[3],.05)==(p.adjust(p,"holm")[1]<=.05))
}
