# With equal group sizes the conditional distribution is symmetric.
# Both tails, including tables as probable as the observed one, are
# exactly twice the smaller tail (capped at 1). Compare with fisher.test.
event_fisher <- function(n) {
  x <- 0:n
  pmin(2*phyper(outer(x,x,pmin),n,n,outer(x,x,"+")),1)
}

# Holm step-down for the first pair among all three pairs. Keep even
# a pair with no events in the family, counting it as a non-rejection.
event_holm <- function(p,q,r,alpha) {
  p<=alpha/3 | (p<=alpha/2 & pmin(q,r)<=alpha/3) |
    (p<=alpha & pmin(q,r)<=alpha/3 & pmax(q,r)<=alpha/2)
}

event_binary <- function(rates,alpha,target,fixed,loss) {
  limit <- if(length(rates)==2) 300 else 80
  if(fixed>limit) stop(sprintf("Available count exceeds the exact search limit of %d per group.",limit))
  # Condition on the second group's count for the reverse question.
  weights <- function(n) {
    p <- event_fisher(n)
    reject <- p<=alpha
    if(length(rates)==3) {
      reject <- matrix(0,n+1,n+1)
      prob <- dbinom(0:n,n,rates[3])
      for(j in seq_len(n+1)) {
        q <- p[,j]
        reject <- reject+prob[j]*event_holm(p,q,rep(q,each=n+1),alpha)
      }
    }
    drop(dbinom(0:n,n,rates[1]) %*% reject)
  }
  first <- NA_integer_
  power <- numeric(limit)
  # Scan the entire supported interval, including later dips.
  for(n in 2:limit) {
    w <- weights(n)
    if(n==fixed) available <- w
    power[n] <- sum(w*dbinom(0:n,n,rates[2]))
    if(is.na(first) && power[n]>=target) first <- n
  }
  if(is.na(first)) stop(sprintf("No count reached the target through %d per group. Check the assumptions.",limit))
  grid <- 2:n
  dips <- grid[-1][diff(power[grid]) < -1e-10]
  dip <- sprintf("Checked every count from 2 to %d. No later drop in that range.",n)
  if(length(dips)) {
    below <- grid[grid>first & power[grid]<target]
    j <- if(length(below)) below[1] else dips[which.min(abs(dips-first))]
    dip <- sprintf("Power dips from %.2f%% at %d to %.2f%% at %d. Checked every count through %d. %s",
      power[j-1]*100,j-1,power[j]*100,j,n,if(length(below))
      sprintf("Below target again at %s.",paste(head(below,6),collapse=", ")) else
      if(n==first) "Later counts are outside the search limit." else "Use the curve to check larger counts.")
  } else if(n==first) dip <- "At the search limit. Later counts were not checked."
  direction <- sign(diff(rates[1:2]))
  at <- function(d) sum(available*dbinom(0:fixed,fixed,rates[1]+direction*d))
  end <- if(direction==1) 1-rates[1] else rates[1]
  # Scan in the specified direction before refining the first crossing.
  steps <- seq(0,end,length.out=501)
  index <- which(vapply(steps,at,0)>=target)[1]
  reverse <- "No rate in this direction reached the target on the search grid."
  if(!is.na(index) && index>1) {
    d <- uniroot(function(d) at(d)-target,steps[c(index-1,index)],tol=1e-9)$root
    reverse <- sprintf("At %d per group, about %.2f%% in group 2 would reach the target (%.2f percentage points apart).",
      fixed,100*(rates[1]+direction*d),100*d)
  }
  prepare <- ceiling(signif(first/(1-loss),14))
  if(!is.finite(prepare) || prepare>1e7) stop("Check the share without a known outcome.")
  enough <- pbinom(first-1,prepare,1-loss,lower.tail=FALSE)^length(rates)
  list(enough=enough,n=first,prepare=prepare,total=prepare*length(rates),power=power[first],
       fixed_power=power[fixed],reverse=reverse,dip=dip,
       curve=lapply(grid,function(i) list(n=i,p=power[i])))
}

# Rates are event-free probabilities at the longest follow-up. Times in
# these two functions are fractions of that horizon. Exposure lengths
# are equally likely and independent of the treatment and event time.
event_seed <- function(rates,alpha,target,loss,follow) {
  lambda <- -log(rates[1:2])
  hr <- lambda[2]/lambda[1]
  events <- 4*((qnorm(1-alpha/2)+qnorm(target))/log(hr))^2
  total <- lambda-log1p(-loss)
  q <- mean(lambda/total*rowMeans(-expm1(-outer(total,follow))))
  list(hr=hr,events=events,q=q,initial=ceiling(events/(2*q)))
}

# Each column of a draw is one study. Rows are observed events and
# censorings at the end of each interval. Count events before tied censors.
event_bins <- function(rate,loss,periods,follow) {
  lambda <- -log(rate)
  h <- lambda-log1p(-loss)
  time <- seq_len(periods)/periods
  start <- (seq_len(periods)-1)/periods
  present <- rowMeans(outer(time,follow,"<="))
  exits <- present*exp(-h*start)*(-expm1(-h/periods))
  event <- exits*lambda/h
  censor <- exits-event+exp(-h*time)*rowMeans(outer(time,follow,"=="))
  c(event,censor)
}

# Batched two-group version of sandhill_survival$sums and chi_of.
event_rank <- function(x,y,n) {
  a <- b <- n
  u <- v <- 0
  periods <- nrow(x)/2
  for(i in seq_len(periods)) {
    risk <- a+b
    d <- x[i,]+y[i,]
    f <- a/pmax(1,risk)
    u <- u+x[i,]-d*f
    v <- v+d*(risk-d)/pmax(1,risk-1)*f*(1-f)
    a <- a-x[i,]-x[periods+i,]
    b <- b-y[i,]-y[periods+i,]
  }
  ifelse(v>0,pchisq(u^2/v,1,lower.tail=FALSE),NA_real_)
}

event_time <- function(rates,alpha,target,fixed,loss,periods,follow) {
  initial <- event_seed(rates,alpha,target,loss,follow)
  if(!is.finite(initial$initial) || initial$initial>5000)
    stop("The event approximation needs over 5,000 per group. Check the assumptions.")
  old <- get0(".Random.seed",.GlobalEnv,inherits=FALSE)
  kind <- RNGkind()
  on.exit({
    do.call(RNGkind,as.list(kind))
    if(is.null(old)) rm(".Random.seed",envir=.GlobalEnv) else assign(".Random.seed",old,.GlobalEnv)
  })
  cache <- new.env(parent=emptyenv())
  trial <- function(n,B=2000L,prob=rates,stream=0L) {
    key <- paste(c(n,B,prob,stream),collapse="/")
    if(!is.null(cache[[key]])) return(cache[[key]])
    set.seed(1831L+as.integer(n)+10000L*stream,kind="L'Ecuyer-CMRG",normal.kind="Inversion",sample.kind="Rejection")
    draws <- lapply(prob,function(s) rmultinom(B,n,event_bins(s,loss,periods,follow)))
    p <- event_rank(draws[[1]],draws[[2]],n)
    hit <- p<=alpha
    if(length(draws)==3) {
      q <- event_rank(draws[[1]],draws[[3]],n)
      r <- event_rank(draws[[2]],draws[[3]],n)
      hit <- event_holm(p,q,r,alpha)
      # Like p.adjust(p, "holm"), omit undefined secondary p-values.
      only <- is.na(q) | is.na(r)
      other <- ifelse(is.na(q),r,q)
      hit[only] <- (p<=alpha/2 | (p<=alpha & (is.na(other) | other<=alpha/2)))[only]
    }
    z <- list(p=sum(hit,na.rm=TRUE)/B,missing=sum(is.na(p)))
    cache[[key]] <- z
    z
  }
  # Bracket coarsely, then confirm at the proposed n and its neighbours
  # using fresh streams. These are estimates, not exact crossing points.
  lo <- 1
  hi <- max(2,initial$initial)
  while(trial(hi)$p<target) {
    if(hi>=5000) stop("The log-rank search reached 5,000 per group without reaching the target.")
    lo <- hi
    hi <- min(5000,2*hi)
  }
  while(hi-lo>1) {
    mid <- floor((hi+lo)/2)
    if(trial(mid)$p>=target) hi <- mid else lo <- mid
  }
  B <- 20000L
  confirm <- function(n) trial(n,B,stream=1L)
  n <- hi
  for(i in 1:10) {
    p <- confirm(n)$p
    if(p>=target) break
    n <- min(5000,n+max(1,ceiling(n*(target-p)/.4)))
  }
  if(confirm(n)$p<target) stop("Could not confirm the target within the simulation limit.")
  neighbour <- max(2,n-1)
  before <- confirm(neighbour)$p
  after <- confirm(n+1)$p
  value <- confirm(n)
  grid <- sort(unique(c(round(seq(2,max(n,fixed)*1.12,length.out=12)),neighbour,n,n+1,fixed)))
  curve <- lapply(grid,function(i) list(n=i,p=if(i %in% c(neighbour,n,n+1,fixed)) confirm(i)$p else trial(i)$p))
  # Change group 2 only, in the specified direction.
  direction <- sign(rates[2]-rates[1])
  left <- 0
  right <- if(direction==1) .999999-rates[1] else rates[1]-.000001
  candidate <- function(d) {
    prob <- rates
    prob[2] <- prob[1]+direction*d
    trial(fixed,3000L,prob,2L)$p
  }
  reverse <- "No detectable rate found in this direction at the available count."
  if(right>0 && candidate(right)>=target) {
    for(i in 1:10) {
      mid <- (left+right)/2
      if(candidate(mid)>=target) right <- mid else left <- mid
    }
    s <- rates[1]+direction*right
    reverse <- sprintf("Approximate group 2 threshold at %d per group: %.1f%% event-free (hazard ratio %.3g).",
                       fixed,100*s,log(s)/log(rates[1]))
  }
  h <- qnorm(.975)
  middle <- (value$p+h^2/(2*B))/(1+h^2/B)
  half <- h*sqrt(value$p*(1-value$p)/B+h^2/(4*B^2))/(1+h^2/B)
  warning <- if(middle-half<=target || before>=target)
    "Borderline. The simulation cannot establish a unique minimum." else ""
  null <- trial(n,B,rep(rates[1],length(rates)),3L)$p
  list(null=null,n=n,prepare=n,total=n*length(rates),power=value$p,fixed_power=confirm(fixed)$p,
       reverse=reverse,curve=curve,events=initial$events,initial=initial$initial,hr=initial$hr,q=initial$q,
       evidence=sprintf("%d of 20,000 detections. Wilson 95%% interval %.2f–%.2f%%. %d untestable runs count as misses. %s",
          round(value$p*B),100*(middle-half),100*(middle+half),value$missing,warning),
       neighbours=sprintf("At %d per group: %.2f%%. At %d: %.2f%%. False positives for this pair under equal rates: %.2f%%.",neighbour,before*100,n+1,after*100,100*null))
}

size_events <- function(a) {
  time <- identical(a$design,"time")
  if(!identical(a$purpose,"next") || !identical(a$unit,"animal"))
    stop("Plan a new study with independent animals.")
  if(is.null(a$cause) || !a$cause %in% c("death","other")) stop("Resolve competing deaths before calculating.")
  if(time && !identical(a$hazards,"constant")) stop("Crossing hazards need a different plan.")
  if(any(!vapply(list(a$outcome,a$source,a$origin),function(x) is.character(x) && nzchar(trimws(x)),TRUE)))
    stop("Give the event, starting point and source of the rates.")
  values <- function(x,label) {
    v <- suppressWarnings(as.numeric(head(strsplit(paste0(x,",."),",",fixed=TRUE)[[1]],-1)))
    if(!length(v) || any(!is.finite(v))) stop(paste("Check",label))
    v
  }
  whole <- function(x,label,limit) {
    v <- values(x,label)
    if(any(v<1 | v!=floor(v) | v>limit)) stop(paste("Check",label))
    v
  }
  fixed <- whole(a$fixed,"available count",5000)
  if(length(fixed)!=1 || fixed<2) stop("Use at least two per group.")
  days <- whole(a$days,"follow-up days",3650)
  if((!time && length(days)!=1) || length(days)>12) stop("Use one assessment day or up to 12 entry batches.")
  rates <- values(a$rates,"percentages")/100
  if(!length(rates) %in% 2:3 || any(rates<0 | rates>1) || (time && any(rates<=0 | rates>=1)) || rates[1]==rates[2])
    stop("Give two or three percentages, with different first and second rates. Survival needs rates strictly between 0 and 100.")
  target <- size_number(a$power,"power",100)/100
  alpha <- size_number(a$alpha,"alpha",50)/100
  if(alpha<.0001 || target<=.5 || target>.99) stop("Use alpha of at least 0.01% and power above 50% through 99%.")
  loss <- size_number(a$loss,"independent loss",100,zero=TRUE)/100
  args <- list(rates=rates,alpha=alpha,target=target,fixed=fixed,loss=loss)
  test <- if(time) "log-rank" else "Fisher’s exact"
  z <- if(time) {
    step <- whole(a$step,"recording interval",3650)
    if(length(step)!=1 || any(days%%step!=0) || max(days)/step>120)
      stop("Use up to 120 equal intervals that divide every follow-up length.")
    args$periods <- max(days)/step
    args$follow <- days/max(days)
    do.call(event_time,args)
  } else do.call(event_binary,args)
  z$endpoint <- TRUE
  z$test <- paste(test,if(length(rates)==3)"· Holm across all three pairs, planning groups 1 vs 2" else "· two independent groups")
  z$summary <- if(time) sprintf(paste("Schoenfeld: %d events for groups 1 and 2 (%.2f before rounding),",
    "hazard ratio %.3g, %.2f%% expected to have an observed event. Initial estimate: %d per group before simulation.",
    "The log-rank simulation includes censoring. %s"),ceiling(z$events),z$events,z$hr,z$q*100,z$initial,
    if(z$q*2*z$n<10) "Few events. The chi-squared approximation may be unreliable." else "") else
    sprintf("Group 2 minus group 1: %+.2f percentage points. First count reaching the target: %d per group.",
            100*diff(rates[1:2]),z$n)
  z$assumptions <- if(time) sprintf(paste("Exponential event times. Follow-up from %s for %s days (equally likely),",
    "recorded every %d days. Independent dropout probability %.2f%% by day %d in the absence of events.",
    "Censor at last observation. Events precede tied censoring. Seed 1831 plus count and stream offset."),
    a$origin,paste(days,collapse=", "),step,100*loss,max(days)) else
    sprintf("Day %d from %s. Allow %.2f%% unknown outcomes on average. Unknown outcomes stay separate. Chance of retaining enough in every group: %.1f%%.",days,a$origin,100*loss,100*z$enough)
  z$methods <- paste(sprintf("For %s we planned a two-sided %s test (alpha %g)%s.",a$outcome,test,alpha,
     if(length(rates)==3)" for groups 1 vs 2 with Holm correction across all pairs" else ""),
     sprintf("Expected %s percentages by day %d in group order: %s (%s).",if(time)"event-free" else "event",
       max(days),paste(100*rates,collapse=", "),a$source),z$assumptions,z$summary,
     sprintf("%d per group give %.2f%% power (target %.1f%%). Prepare %d per group, %d animals total.",
       z$n,z$power*100,target*100,z$prepare,z$total),if(time)z$evidence else z$dip,
     if(time) "Schoenfeld (1983), unweighted log-rank." else "R stats::fisher.test, exact enumeration.",
     "ARRIVE 2.0 item 2, NC3Rs EDA.")
  functions <- c("event_holm",if(time)c("event_seed","event_bins","event_rank","event_time") else c("event_fisher","event_binary"))
  defs <- vapply(functions,function(key) paste(key,"<-",paste(deparse(get(key)),collapse="\n")),"")
  z$code <- paste0("local({\n",paste(defs,collapse="\n"),"\ndo.call(",tail(functions,1),",",
                   paste(capture.output(dput(args)),collapse="\n"),")\n})")
  list(sentence=sprintf("%d per group. Prepare %d animals.",z$n,z$total),facts=z)
}
